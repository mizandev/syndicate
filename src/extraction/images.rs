//! Picks the story's own main photo. `og:image` is only a fallback: publishers often stamp
//! it with a watermark, logo banner or advert. Ported from Echosphere's page parser.

use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use url::Url;

/// Logos, icons, avatars, share buttons, ads, tracking pixels and Google News assets.
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:avatar|author|profile|logo|icon|favicon|share|facebook|twitter|badge|google_preferred|preferred_source|news\.google\.com|google[-_]?news|gstatic\.com|googleusercontent\.com|/ads?/|(?:^|[-_/])ad(?:vert)?[-_/]|banner[-_]?ad|ad[-_]?banner|tracking|spacer|pixel|placeholder|spinner|loader|\.svg(?:$|\?))").unwrap()
});

/// Logos, icons, badges and ad images that are never the story's photo.
pub fn is_noise(url: &str) -> bool {
    NOISE.is_match(url)
}

/// Thumbnails and small previews (`/thumb/`, `-150x150.jpg`, `?w=120`).
static THUMBNAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:(?:/|[-_.])(?:thumbnails?|thumbs?|previews?|small|mini|tiny)(?:/|[-_.]|[?#]|$)|[-_](?:[5-9]\d|[12]\d\d)x(?:[5-9]\d|[12]\d\d)(?:\.[a-z0-9]+|[?#]|$)|(?:/resize|crop|thumb)-(?:[5-9]\d|[12]\d\d)x|[?&](?:width|w|height|h)=(?:[1-9]\d|[12]\d\d)(?:&|$))").unwrap()
});

/// Containers holding the hero photo on common news templates.
const LEAD_SELECTOR: &str = "figure img, picture img, [class*='lead'] img, [class*='featured'] img, [class*='hero'] img, img[itemprop='image'], [itemprop='image'] img, [class*='story-element-image'] img, [class*='news-details-img'] img, [class*='dNewsImg'] img, [class*='details-img'] img, [class*='post-thumbnail'] img";

/// Page areas that never hold the story's photo.
fn in_page_chrome(el: &ElementRef) -> bool {
    el.ancestors().filter_map(ElementRef::wrap).any(|a| {
        let v = a.value();
        if matches!(v.name(), "header" | "footer" | "nav" | "aside") {
            return true;
        }
        let class = v.attr("class").unwrap_or("").to_lowercase();
        let id = v.attr("id").unwrap_or("").to_lowercase();
        [
            "related", "recommend", "more-news", "morenews", "sidebar", "widget", "trending",
            "popular", "carousel", "slider", "advert", "most-read", "latest", "footer", "header",
            "menu", "comment",
        ]
        .iter()
        .any(|t| class.contains(t) || id.contains(t))
            // Some sites wrap the whole story in a "...sidebar-page-container news-details".
            && !["news-details", "details", "article", "story", "content", "post-body"]
                .iter()
                .any(|keep| class.contains(keep))
    })
}

fn usable(url: &str) -> bool {
    !NOISE.is_match(url) && !THUMBNAIL.is_match(url)
}

fn absolute(base: Option<&Url>, raw: &str) -> Option<String> {
    let raw = raw.trim().replace("&amp;", "&");
    if raw.len() < 8 || raw.starts_with("data:") {
        return None;
    }
    let url = match Url::parse(&raw) {
        Ok(u) => u,
        Err(_) => base?.join(&raw).ok()?,
    };
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(plain_format(url.to_string()))
}

/// Drupal-style "photo.jpg.avif" / "photo.jpg.webp" derivatives also exist as the plain
/// JPEG, which Facebook and every viewer accept.
fn plain_format(url: String) -> String {
    let (path, query) = url
        .split_once('?')
        .map_or((url.as_str(), None), |(p, q)| (p, Some(q)));
    let lower = path.to_lowercase();
    for modern in [".avif", ".webp"] {
        if let Some(stripped) = lower.strip_suffix(modern)
            && [".jpg", ".jpeg", ".png"]
                .iter()
                .any(|e| stripped.ends_with(e))
        {
            let path = &path[..path.len() - modern.len()];
            return match query {
                Some(q) => format!("{path}?{q}"),
                None => path.to_string(),
            };
        }
    }
    url
}

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A long file token (hash or id) shared by two image URLs means they are the same photo.
fn same_photo(a: &str, b: &str) -> bool {
    let name = |u: &str| {
        u.split('?')
            .next()
            .unwrap_or(u)
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let (a, b) = (name(a), name(b));
    a.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 12)
        .any(|t| b.contains(t))
}

/// The largest candidate in a `srcset` (by `w` or `x` descriptor).
pub fn best_srcset(srcset: &str, base: Option<&Url>) -> Option<String> {
    srcset
        .split(',')
        .filter_map(|entry| {
            let mut parts = entry.split_whitespace();
            let url = absolute(base, parts.next()?)?;
            let size = parts
                .next()
                .and_then(|d| d.trim_end_matches(['w', 'x']).parse::<f64>().ok())
                .unwrap_or(1.0);
            usable(&url).then_some((size, url))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, url)| url)
}

/// The real address of an `<img>`: largest `srcset` entry, then lazy-load attributes, then `src`.
pub fn image_source(img: &ElementRef, base: Option<&Url>) -> Option<String> {
    let v = img.value();
    if let Some(set) = v.attr("srcset").or_else(|| v.attr("data-srcset"))
        && let Some(url) = best_srcset(set, base)
    {
        return Some(url);
    }
    [
        "data-src",
        "data-original",
        "data-lazy-src",
        "data-hi-res-src",
        "data-url",
        "src",
    ]
    .iter()
    .filter_map(|a| v.attr(a))
    .filter_map(|raw| absolute(base, raw))
    .find(|url| usable(url))
}

/// Images declared smaller than this are icons or thumbnails.
fn too_small(img: &ElementRef) -> bool {
    ["width", "height"].iter().any(|a| {
        img.value()
            .attr(a)
            .and_then(|v| v.trim_end_matches("px").parse::<u32>().ok())
            .is_some_and(|n| n < 200)
    })
}

/// The story's main photo, in order of confidence: an image whose alt text is the headline,
/// a hero image in the story area, then the first photo inside the story body. When the
/// social image is a larger copy of the same photo, that copy is used.
pub fn main_photo(
    document: &Html,
    body_html: Option<&str>,
    page_url: &str,
    title: Option<&str>,
    og_image: Option<&str>,
) -> Option<String> {
    let photo = pick_photo(document, body_html, page_url, title)?;
    Some(match og_image {
        Some(og) if same_photo(&photo, og) && usable(og) => og.replace("&amp;", "&"),
        _ => photo,
    })
}

fn pick_photo(
    document: &Html,
    body_html: Option<&str>,
    page_url: &str,
    title: Option<&str>,
) -> Option<String> {
    let base = Url::parse(page_url).ok();
    let all = Selector::parse("img").ok()?;
    if let Some(title) = title.map(norm).filter(|t| t.chars().count() >= 10) {
        let by_alt = document
            .select(&all)
            .filter(|img| {
                let alt = norm(img.value().attr("alt").unwrap_or(""));
                alt.chars().count() >= 10
                    && (alt == title || title.starts_with(&alt) || alt.starts_with(&title))
            })
            .filter(|img| !in_page_chrome(img) && !too_small(img))
            .find_map(|img| image_source(&img, base.as_ref()));
        if by_alt.is_some() {
            return by_alt;
        }
    }
    let lead = Selector::parse(LEAD_SELECTOR).ok()?;
    let from_page = document
        .select(&lead)
        .filter(|img| !in_page_chrome(img) && !too_small(img))
        .find_map(|img| image_source(&img, base.as_ref()));
    from_page.or_else(|| {
        let body = Html::parse_fragment(body_html?);
        body.select(&all)
            .filter(|img| !too_small(img))
            .find_map(|img| image_source(&img, base.as_ref()))
    })
}

#[cfg(test)]
mod tests {
    use super::{Html, Url, best_srcset, main_photo};

    #[test]
    fn picks_largest_srcset_and_skips_noise() {
        let base = Url::parse("https://news.example/a").ok();
        assert_eq!(
            best_srcset(
                "/img/p-480.jpg 480w, /img/p-1280.jpg?w=1280&amp;q=75 1280w",
                base.as_ref()
            )
            .as_deref(),
            Some("https://news.example/img/p-1280.jpg?w=1280&q=75")
        );
        assert_eq!(best_srcset("/logo.png 2x", base.as_ref()), None);
    }

    #[test]
    fn prefers_story_photo_over_og_and_sidebar() {
        let html = r#"<html><head><meta property="og:image" content="https://news.example/og-watermarked.jpg"></head><body>
            <header><figure><img src="https://news.example/brand.jpg"></figure></header>
            <div class="related-news"><figure><img src="https://news.example/other-story.jpg"></figure></div>
            <article><figure><img src="data:image/gif;base64,R0" data-src="/media/story-photo.jpg"></figure><p>Text</p></article>
            </body></html>"#;
        let doc = Html::parse_document(html);
        assert_eq!(
            main_photo(&doc, None, "https://news.example/a", None, None).as_deref(),
            Some("https://news.example/media/story-photo.jpg")
        );
    }

    #[test]
    fn headline_alt_wins_and_same_photo_upgrades_to_og() {
        let html = r#"<html><body><div class="latest"><img src="/x/other.jpg" alt="Some other headline entirely"></div>
            <div class="details"><img src="/uploads/img_mid/image_380x240_442e13aa71ca6592f9c5b5376297c456.jpg" alt="Rokeya Hall fair held at JU"></div>
            <figure><img src="/promo/banner-photo.jpg"></figure></body></html>"#;
        let doc = Html::parse_document(html);
        let og = "https://news.example/uploads/img_slider/image_1200x630_442e13aa71ca6592f9c5b5376297c456.jpg";
        assert_eq!(
            main_photo(
                &doc,
                None,
                "https://news.example/a",
                Some("Rokeya Hall fair held at JU"),
                Some(og)
            )
            .as_deref(),
            Some(og)
        );
    }

    #[test]
    fn avif_derivative_becomes_jpeg() {
        assert_eq!(
            super::plain_format("https://n.example/styles/big_1/public/a/photo.jpg.avif".into()),
            "https://n.example/styles/big_1/public/a/photo.jpg"
        );
    }
}
