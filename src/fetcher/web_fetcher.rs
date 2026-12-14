//! Zero-cost web page fetcher: direct residential `reqwest` + local headless Edge/Chrome fallback.
//! Eliminates Browserless and remote Render sidecar dependencies.

use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Client;
use tokio::process::Command;

const USER_AGENTS: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
];

#[derive(Debug, Clone)]
pub struct FetchResult {
    pub html: String,
    pub status: u16,
    pub tier_used: &'static str,
}

/// Detects Cloudflare / DDoS-Guard / short block challenge HTML signatures.
pub fn is_waf_challenge(html: &str) -> bool {
    let trimmed = html.trim();
    if trimmed.is_empty() {
        return true;
    }
    let sample_end = trimmed
        .char_indices()
        .nth(4096)
        .map(|(i, _)| i)
        .unwrap_or(trimmed.len());
    let lower = trimmed[..sample_end].to_lowercase();

    if trimmed.len() < 150
        && (lower.contains("forbidden")
            || lower.contains("access denied")
            || lower.contains("blocked")
            || lower.contains("unauthorized"))
    {
        return true;
    }

    lower.contains("just a moment...")
        || lower.contains("checking your browser")
        || lower.contains("cf-browser-verification")
        || lower.contains("challenges.cloudflare.com")
        || lower.contains("waf challenge")
        || lower.contains("ddos-guard")
        || lower.contains("attention required! | cloudflare")
        || lower.contains("turnstile")
}

/// A throwaway browser profile for one headless run. Using the user's own profile makes
/// Edge print errors (its named pipe and enclave are already taken by the open browser)
/// and can hand the job to the running browser instead. Removed when dropped.
pub struct HeadlessProfile {
    dir: PathBuf,
}

impl HeadlessProfile {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "syndicate-headless-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self { dir }
    }

    /// Flags for a quiet headless run in this profile, before the run's own flags.
    pub fn args(&self) -> Vec<String> {
        [
            "--headless",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-sync",
            "--disable-features=msEdgeEnclave,Translate,OptimizationHints,MediaRouter",
            "--log-level=3",
        ]
        .iter()
        .map(|s| s.to_string())
        .chain(std::iter::once(format!(
            "--user-data-dir={}",
            self.dir.display()
        )))
        .collect()
    }
}

impl Default for HeadlessProfile {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HeadlessProfile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Discovers locally installed Chromium-based browser (`msedge.exe` / `chrome.exe`) for $0 fallback.
pub fn find_local_chromium(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let path = PathBuf::from(custom);
        if path.exists() {
            return Some(path);
        }
    }

    let candidates: &[&str] = &[
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ];

    candidates
        .iter()
        .map(Path::new)
        .find(|path| path.exists())
        .map(Path::to_path_buf)
}

/// Fetches HTML using direct `reqwest`, falling back to local headless browser DOM dump on WAF/403.
pub async fn fetch_with_local_fallback(
    client: &Client,
    url: &str,
    browser_override: Option<&str>,
) -> FetchResult {
    let ua = USER_AGENTS[0];
    if let Ok(resp) = client
        .get(url)
        .timeout(Duration::from_secs(12))
        .header("User-Agent", ua)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://news.google.com/")
        .send()
        .await
    {
        let status = resp.status().as_u16();
        if let Ok(html) = resp.text().await
            && (200..300).contains(&status)
            && !is_waf_challenge(&html)
        {
            return FetchResult {
                html,
                status,
                tier_used: "direct_desktop",
            };
        }
    }

    if let Some(browser) = find_local_chromium(browser_override) {
        // A headless browser process can otherwise wait indefinitely on a stalled page.
        let profile = HeadlessProfile::new();
        let browser_result = tokio::time::timeout(
            Duration::from_secs(20),
            Command::new(browser)
                .args(profile.args())
                .args([
                    "--no-sandbox",
                    "--disable-dev-shm-usage",
                    "--virtual-time-budget=8000",
                    "--dump-dom",
                    url,
                ])
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await;

        if let Ok(Ok(output)) = browser_result
            && output.status.success()
        {
            let html = String::from_utf8_lossy(&output.stdout).into_owned();
            if !html.trim().is_empty() && !is_waf_challenge(&html) {
                return FetchResult {
                    html,
                    status: 200,
                    tier_used: "local_headless_browser",
                };
            }
        }
    }

    FetchResult {
        html: String::new(),
        status: 502,
        tier_used: "failed",
    }
}
