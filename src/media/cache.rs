//! Local copies of article photos for showing in the app. Photos are fetched once into
//! `<data>/media/articles/` and named after a hash of their URL, so later runs reuse them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36";

fn stem(url: &str) -> String {
    Sha256::digest(url.as_bytes())
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A saved photo and its width-to-height ratio, so the app can size it without
/// stretching or centring it.
#[derive(Clone, Debug)]
pub struct CachedImage {
    pub path: PathBuf,
    pub aspect: f32,
}

impl CachedImage {
    pub fn load(path: PathBuf) -> Self {
        let aspect = std::fs::read(&path)
            .ok()
            .and_then(|bytes| super::parse_image_dimensions(&bytes))
            .map(|d| d.aspect_ratio())
            .filter(|a| a.is_finite() && *a > 0.2 && *a < 5.0)
            .unwrap_or(16.0 / 9.0);
        Self { path, aspect }
    }
}

pub fn article_image_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("media").join("articles")
}

/// The saved copy of `url`, if it was fetched before.
pub fn cached_article_image(data_dir: &Path, url: &str) -> Option<PathBuf> {
    let stem = stem(url);
    ["jpg", "png", "webp", "gif"]
        .iter()
        .map(|ext| article_image_dir(data_dir).join(format!("{stem}.{ext}")))
        .find(|p| p.is_file())
}

/// File type from the first bytes; only formats the app can draw.
fn extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG") {
        Some("png")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else {
        None
    }
}

/// Fetches `url` into the cache (once) and returns the local file.
pub async fn fetch_article_image(
    client: &reqwest::Client,
    data_dir: &Path,
    url: &str,
) -> Result<PathBuf> {
    if let Some(path) = cached_article_image(data_dir, url) {
        return Ok(path);
    }
    let mut referer = url::Url::parse(url).context("bad image URL")?;
    referer.set_path("/");
    referer.set_query(None);
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(20))
        .header("User-Agent", UA)
        .header("Accept", "image/jpeg,image/png,image/webp,image/*;q=0.8")
        .header("Referer", referer.as_str())
        .send()
        .await?;
    if !resp.status().is_success() {
        bail!("HTTP {}", resp.status().as_u16());
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_BYTES {
        bail!("image too large");
    }
    let ext = extension(&bytes).context("not a JPEG, PNG, WebP or GIF")?;
    let dir = article_image_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.{ext}", stem(url)));
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn recognises_drawable_formats_only() {
        assert_eq!(super::extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(super::extension(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(super::extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(super::extension(b"\0\0\0 ftypavif"), None);
    }

    #[test]
    fn same_url_same_file() {
        let dir = std::env::temp_dir();
        assert_eq!(
            super::cached_article_image(&dir, "https://x.invalid/a.jpg"),
            None
        );
        assert_eq!(super::stem("a"), super::stem("a"));
        assert_ne!(super::stem("a"), super::stem("b"));
    }
}
