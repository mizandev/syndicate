//! Zero-cost 3-grid branded social card generator ported from
//! `echosphere/legacy/python/src/news_bot/branding.py` and `SocialCardPreview.tsx`.
//!
//! Renders crisp multi-script HTML cards using the user's locally installed
//! Microsoft Edge / Google Chrome binary in headless screenshot mode ($0 cost).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use tokio::process::Command;

use crate::domain::NicheBranding;
use crate::fetcher::find_local_chromium;

#[derive(Debug, Clone)]
pub struct CardRenderRequest<'a> {
    pub headline: &'a str,
    pub date_label: &'a str,
    pub source_label: &'a str,
    pub background_path: Option<&'a Path>,
    pub branding: &'a NicheBranding,
    /// A font chosen for the niche (installed or Google Font), used ahead of bundled fonts.
    pub custom_font: Option<crate::fonts::CustomFont>,
}

/// Maps aspect ratio tokens (`1:1`, `4:5`, `16:9`) to Facebook-friendly pixel dimensions.
pub fn aspect_dimensions(ratio: &str) -> (u32, u32) {
    match ratio {
        "4:5" => (1080, 1350),
        "16:9" => (1280, 720),
        _ => (1080, 1080),
    }
}

fn html_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn file_to_data_uri(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_else(|| "png".to_string());
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "image/png",
    };
    Some(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

/// Builds a self-contained HTML document representing Syndicate's 3-grid social visual card.
pub fn build_brand_card_html(req: &CardRenderRequest<'_>) -> String {
    let (width, height) = aspect_dimensions(&req.branding.aspect_ratio);
    let bg_style = req
        .background_path
        .and_then(file_to_data_uri)
        .map(|uri| format!("background-image: url('{uri}'); background-size: cover; background-position: center;"))
        .unwrap_or_else(|| "background: linear-gradient(135deg, #0f172a 0%, #1e293b 100%);".to_string());

    let logo_html = req
        .branding
        .logo_path
        .as_deref()
        .map(Path::new)
        .and_then(file_to_data_uri)
        .map(|uri| {
            format!(r#"<img src="{uri}" style="height:36px;width:auto;object-fit:contain;" />"#)
        })
        .unwrap_or_default();

    let all_text = format!(
        "{} {} {} {}",
        req.headline, req.branding.brand_text, req.date_label, req.source_label
    );
    let (font_faces, font_family) =
        super::fonts::card_font_css(&all_text, req.custom_font.as_ref());
    let headline_dir = if super::fonts::is_rtl(req.headline) {
        "rtl"
    } else {
        "ltr"
    };
    let headline = html_escape(req.headline);
    let brand_text = html_escape(&req.branding.brand_text);
    let date_label = html_escape(req.date_label);
    let source_label = html_escape(req.source_label);

    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8" />
<style>
{font_faces}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    width: {width}px;
    height: {height}px;
    overflow: hidden;
    font-family: {font_family};
    display: flex;
    flex-direction: column;
    background: #020617;
  }}
  .grid1 {{
    position: relative;
    flex: 1;
    display: flex;
    align-items: flex-end;
    {bg_style}
  }}
  .scrim {{
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, rgba(0,0,0,0.92) 0%, rgba(0,0,0,0.45) 45%, rgba(0,0,0,0.08) 100%);
  }}
  .headline-wrap {{
    position: relative;
    z-index: 2;
    padding: 40px 44px 32px;
    width: 100%;
  }}
  .headline {{
    color: {title_color};
    font-size: {title_px}px;
    font-weight: 800;
    line-height: 1.24;
    text-shadow: 0 4px 18px rgba(0,0,0,0.9);
  }}
  .grid2 {{
    background: {g2_bg};
    color: {g2_fg};
    border-top: 4px solid {divider};
    padding: 16px 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 24px;
    font-weight: 700;
  }}
  .brand-pill {{
    display: flex;
    align-items: center;
    gap: 12px;
    color: {branding_color};
  }}
  .grid3 {{
    background: {g3_bg};
    color: {g3_fg};
    padding: 12px 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 20px;
    font-weight: 600;
  }}
</style>
</head>
<body>
  <div class="grid1">
    <div class="scrim"></div>
    <div class="headline-wrap">
      <div class="headline" dir="{headline_dir}">{headline}</div>
    </div>
  </div>
  <div class="grid2">
    <div class="brand-pill">{logo_html}<span>{brand_text}</span></div>
    <div>{date_label}</div>
  </div>
  <div class="grid3">
    <span>{source_label}</span>
    <span>SYNDICATE</span>
  </div>
</body>
</html>"#,
        title_color = req.branding.title_color,
        title_px = req.branding.title_font_base_px,
        g2_bg = req.branding.second_grid_bg_color,
        g2_fg = req.branding.second_grid_text_color,
        divider = req.branding.divider_color,
        branding_color = req.branding.branding_color,
        g3_bg = req.branding.third_grid_bg_color,
        g3_fg = req.branding.third_grid_text_color,
    )
}

/// Renders the card HTML into a PNG file at `output_png` using local headless Edge/Chrome.
pub async fn render_card_png(
    req: &CardRenderRequest<'_>,
    output_png: &Path,
    browser_override: Option<&str>,
) -> Result<PathBuf> {
    let browser = find_local_chromium(browser_override).context(
        "No local Microsoft Edge or Google Chrome installation found for headless card rendering",
    )?;

    if let Some(parent) = output_png.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let html = build_brand_card_html(req);
    let html_path = output_png.with_extension("html");
    std::fs::write(&html_path, html)?;

    let (width, height) = aspect_dimensions(&req.branding.aspect_ratio);
    let file_url = format!(
        "file:///{}",
        html_path
            .canonicalize()
            .unwrap_or_else(|_| html_path.clone())
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );

    // The browser's own log lines ("bytes written to file", Edge profile warnings) are
    // not ours to show; a failed render is detected from the missing PNG below.
    let profile = crate::fetcher::HeadlessProfile::new();
    let status = Command::new(browser)
        .args(profile.args())
        .args([
            "--hide-scrollbars",
            &format!("--window-size={width},{height}"),
            &format!("--screenshot={}", output_png.display()),
            &file_url,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .context("failed to execute local headless browser")?;

    let _ = std::fs::remove_file(&html_path);

    if !status.success() || !output_png.exists() {
        bail!(
            "headless browser failed to produce PNG at {}",
            output_png.display()
        );
    }

    Ok(output_png.to_path_buf())
}
