//! Font choices shared by the app UI and social cards.
//!
//! A choice is stored as a short spec string:
//! - `""`: the bundled default (UN Bangla for Bengali, Noto for other scripts);
//! - `system:Family Name`: a font installed in Windows;
//! - `google:Family Name`: a Google Font, downloaded once into `<data>/fonts/google/`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Family name of the bundled Bengali font.
pub const DEFAULT_BENGALI_FONT: &str = "UN Bangla";

/// Setting key for the font used for Bengali text inside the app.
pub const UI_BENGALI_FONT_SETTING: &str = "ui.bengali_font";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontSpec {
    Default,
    System(String),
    Google(String),
}

impl FontSpec {
    pub fn parse(raw: Option<&str>) -> Self {
        let raw = raw.unwrap_or("").trim();
        if let Some(name) = raw
            .strip_prefix("system:")
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            Self::System(name.to_string())
        } else if let Some(name) = raw
            .strip_prefix("google:")
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            Self::Google(name.to_string())
        } else {
            Self::Default
        }
    }

    pub fn to_spec(&self) -> String {
        match self {
            Self::Default => String::new(),
            Self::System(name) => format!("system:{name}"),
            Self::Google(name) => format!("google:{name}"),
        }
    }

    /// Font family name, or `None` for the bundled default.
    pub fn family(&self) -> Option<&str> {
        match self {
            Self::Default => None,
            Self::System(name) | Self::Google(name) => Some(name),
        }
    }

    /// Plain-language description for the UI.
    pub fn describe(&self, default_label: &str) -> String {
        match self {
            Self::Default => default_label.to_string(),
            Self::System(name) => format!("{name} (installed on this PC)"),
            Self::Google(name) => format!("{name} (Google Fonts)"),
        }
    }
}

/// A font a card should use ahead of the bundled ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomFont {
    pub family: String,
    /// (weight, file) to embed; empty for an installed font, which the browser finds by name.
    pub files: Vec<(u16, PathBuf)>,
}

pub fn google_font_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("fonts").join("google")
}

fn file_stem(family: &str) -> String {
    family
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// Downloaded files for a Google Font, sorted by weight.
pub fn google_font_files(data_dir: &Path, family: &str) -> Vec<(u16, PathBuf)> {
    let prefix = format!("{}-", file_stem(family));
    let mut files: Vec<(u16, PathBuf)> = std::fs::read_dir(google_font_dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let weight = name
                .strip_prefix(&prefix)?
                .strip_suffix(".ttf")?
                .parse::<u16>()
                .ok()?;
            Some((weight, entry.path()))
        })
        .collect();
    files.sort();
    files
}

/// Every downloaded Google Font file, for registering with the UI at startup.
pub fn all_downloaded_fonts(data_dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(google_font_dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf")))
        .collect()
}

/// Resolves a spec to the font a card should use first, if any.
pub fn card_font(spec: Option<&str>, data_dir: &Path) -> Option<CustomFont> {
    match FontSpec::parse(spec) {
        FontSpec::Default => None,
        FontSpec::System(family) => Some(CustomFont {
            family,
            files: Vec::new(),
        }),
        FontSpec::Google(family) => {
            let files = google_font_files(data_dir, &family);
            // Not downloaded (yet): ask the browser for it by name rather than failing.
            Some(CustomFont { family, files })
        }
    }
}

/// Google Fonts family names are letters, digits and spaces.
pub fn valid_google_family(family: &str) -> bool {
    let family = family.trim();
    !family.is_empty()
        && family.len() <= 64
        && family
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ' ')
}

fn is_font_file(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0, 1, 0, 0]) | Some(b"true") | Some(b"OTTO")
    )
}

/// Extracts (weight, url) pairs from a Google Fonts CSS response.
pub fn parse_google_css(css: &str) -> Vec<(u16, String)> {
    let mut out = Vec::new();
    for block in css.split("@font-face").skip(1) {
        let weight = block
            .split("font-weight:")
            .nth(1)
            .and_then(|r| r.split(';').next())
            .and_then(|w| w.trim().parse::<u16>().ok())
            .unwrap_or(400);
        let url = block
            .split("url(")
            .nth(1)
            .and_then(|r| r.split(')').next())
            .map(|u| u.trim_matches(['\'', '"', ' ']).to_string());
        if let Some(url) = url
            && url.starts_with("https://fonts.gstatic.com/")
            && !out.iter().any(|(w, _)| *w == weight)
        {
            out.push((weight, url));
        }
    }
    out
}

/// Downloads a Google Font's regular and bold weights (or whatever it has) as TTF files.
/// Returns the saved files. Google Fonts are free and need no API key.
pub async fn download_google_font(family: &str, data_dir: &Path) -> Result<Vec<PathBuf>> {
    let family = family.trim();
    if !valid_google_family(family) {
        bail!("Font names use letters, digits and spaces, for example Hind Siliguri.");
    }
    // A plain client gets TrueType files; browsers are sent WOFF2, which Windows can't load.
    let client = reqwest::Client::builder()
        .user_agent("Syndicate")
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    let query = family.replace(' ', "+");
    let mut css = None;
    for url in [
        format!("https://fonts.googleapis.com/css2?family={query}:wght@400;700"),
        format!("https://fonts.googleapis.com/css2?family={query}"),
    ] {
        let response = client.get(&url).send().await?;
        if response.status().is_success() {
            css = Some(response.text().await?);
            break;
        }
    }
    let css = css.with_context(|| format!("Google Fonts has no font called \"{family}\"."))?;
    let faces = parse_google_css(&css);
    if faces.is_empty() {
        bail!("Google Fonts returned no downloadable files for \"{family}\".");
    }
    let dir = google_font_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let mut saved = Vec::new();
    for (weight, url) in faces {
        let bytes = client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        if !is_font_file(&bytes) {
            bail!("The downloaded file for \"{family}\" is not a font.");
        }
        let path = dir.join(format!("{}-{weight}.ttf", file_stem(family)));
        std::fs::write(&path, &bytes)?;
        saved.push(path);
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_round_trip() {
        assert_eq!(FontSpec::parse(None), FontSpec::Default);
        assert_eq!(
            FontSpec::parse(Some("system: Nirmala UI")),
            FontSpec::System("Nirmala UI".into())
        );
        let g = FontSpec::parse(Some("google:Hind Siliguri"));
        assert_eq!(g, FontSpec::Google("Hind Siliguri".into()));
        assert_eq!(FontSpec::parse(Some(&g.to_spec())), g);
        assert_eq!(FontSpec::parse(Some("google:")), FontSpec::Default);
    }

    #[test]
    fn parses_google_css() {
        let css = "@font-face {\n font-family: 'Hind Siliguri';\n font-weight: 400;\n src: url(https://fonts.gstatic.com/a.ttf) format('truetype');\n}\n@font-face {\n font-weight: 700;\n src: url(https://fonts.gstatic.com/b.ttf) format('truetype');\n}\n@font-face { font-weight: 700; src: url(https://evil.example/x.ttf); }";
        assert_eq!(
            parse_google_css(css),
            vec![
                (400, "https://fonts.gstatic.com/a.ttf".to_string()),
                (700, "https://fonts.gstatic.com/b.ttf".to_string())
            ]
        );
    }

    #[test]
    fn family_names() {
        assert!(valid_google_family("Hind Siliguri"));
        assert!(!valid_google_family("../etc"));
        assert!(!valid_google_family(""));
    }

    #[test]
    fn finds_downloaded_files() {
        let dir = std::env::temp_dir().join(format!("syndicate-fonts-{}", uuid::Uuid::new_v4()));
        let g = google_font_dir(&dir);
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join("Hind_Siliguri-700.ttf"), b"x").unwrap();
        std::fs::write(g.join("Hind_Siliguri-400.ttf"), b"x").unwrap();
        std::fs::write(g.join("Other-400.ttf"), b"x").unwrap();
        let files = google_font_files(&dir, "Hind Siliguri");
        assert_eq!(
            files.iter().map(|f| f.0).collect::<Vec<_>>(),
            vec![400, 700]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
