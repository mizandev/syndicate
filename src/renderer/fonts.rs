//! Fonts bundled into the binary so social cards look identical on every PC, whatever
//! fonts Windows has installed: UN Bangla for Bengali (UNDP Bangladesh) and Noto for the
//! other scripts. Both are licensed under the SIL Open Font License 1.1.
//!
//! Only the scripts a card actually uses are embedded in its HTML, which keeps the
//! page the headless browser loads small.

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

use crate::fonts::CustomFont;
use crate::i18n::{Script, scripts_in};

struct FontPair {
    family: &'static str,
    regular: &'static [u8],
    bold: &'static [u8],
}

macro_rules! font {
    ($file:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/", $file))
    };
}

fn fonts_for(script: Script) -> FontPair {
    match script {
        // Never asked for: scripts without a bundled font use the system's fonts.
        Script::Latin | Script::Other => FontPair {
            family: "Syndicate Latin",
            regular: font!("NotoSans-Regular.ttf"),
            bold: font!("NotoSans-Bold.ttf"),
        },
        Script::Bengali => FontPair {
            family: crate::fonts::DEFAULT_BENGALI_FONT,
            regular: font!("UNBangla-Regular.ttf"),
            bold: font!("UNBangla-Bold.ttf"),
        },
        Script::Devanagari => FontPair {
            family: "Syndicate Devanagari",
            regular: font!("NotoSansDevanagari-Regular.ttf"),
            bold: font!("NotoSansDevanagari-Bold.ttf"),
        },
        Script::Arabic => FontPair {
            family: "Syndicate Arabic",
            regular: font!("NotoSansArabic-Regular.ttf"),
            bold: font!("NotoSansArabic-Bold.ttf"),
        },
        Script::Tamil => FontPair {
            family: "Syndicate Tamil",
            regular: font!("NotoSansTamil-Regular.ttf"),
            bold: font!("NotoSansTamil-Bold.ttf"),
        },
    }
}

/// Text containing Bengali uses UN Bangla for every character (it has Latin glyphs), so
/// mixed Bengali and English stays in one typeface.
fn script_order(text: &str) -> Vec<Script> {
    let found = scripts_in(text);
    let mut scripts = Vec::new();
    if found.contains(&Script::Bengali) {
        scripts.push(Script::Bengali);
    }
    scripts.push(Script::Latin);
    scripts.extend(found.into_iter().filter(|s| *s != Script::Bengali));
    scripts
}

fn data_uri_face(family: &str, weight: u16, bytes: &[u8]) -> String {
    format!(
        "@font-face {{ font-family: '{family}'; font-weight: {weight}; \
         src: url(data:font/ttf;base64,{}) format('truetype'); }}\n",
        BASE64.encode(bytes)
    )
}

fn css_name(family: &str) -> String {
    family.replace(['\'', '\\', '<', '>', ';'], "")
}

/// `@font-face` rules plus the `font-family` stack for a card containing `text`.
/// A chosen font comes first; bundled fonts follow for any characters it lacks.
/// Latin is always included (dates, brand names and outlet names are often Latin).
pub fn card_font_css(text: &str, custom: Option<&CustomFont>) -> (String, String) {
    let mut faces = String::new();
    let mut families = Vec::new();
    if let Some(font) = custom {
        let family = css_name(&font.family);
        for (weight, path) in &font.files {
            if let Ok(bytes) = std::fs::read(path) {
                faces.push_str(&data_uri_face(&family, *weight, &bytes));
            }
        }
        families.push(format!("'{family}'"));
    }
    let scripts = script_order(text);
    for script in scripts {
        let pair = fonts_for(script);
        for (weight, bytes) in [(400, pair.regular), (700, pair.bold)] {
            faces.push_str(&data_uri_face(pair.family, weight, bytes));
        }
        families.push(format!("'{}'", pair.family));
    }
    families.push("'Segoe UI'".into());
    families.push("sans-serif".into());
    (faces, families.join(", "))
}

/// Whether the headline should be laid out right-to-left.
pub fn is_rtl(text: &str) -> bool {
    let mut rtl = 0usize;
    let mut ltr = 0usize;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if crate::i18n::is_rtl_char(c) {
            rtl += 1;
        } else {
            ltr += 1;
        }
    }
    rtl > ltr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_only_needed_scripts() {
        let (faces, family) = card_font_css("Plain headline", None);
        assert!(family.starts_with("'Syndicate Latin'"));
        assert!(!faces.contains("UN Bangla"));

        // Bengali, even mixed with English, puts UN Bangla first.
        let (faces, family) = card_font_css("ঢাকায় Google নিয়োগ", None);
        assert!(faces.contains("UN Bangla"));
        assert!(family.starts_with("'UN Bangla', 'Syndicate Latin'"));

        // A chosen font goes ahead of the bundled ones.
        let custom = CustomFont {
            family: "Hind Siliguri".into(),
            files: Vec::new(),
        };
        let (_, family) = card_font_css("ঢাকা", Some(&custom));
        assert!(family.starts_with("'Hind Siliguri', 'UN Bangla'"));
    }

    #[test]
    fn rtl_detection() {
        assert!(is_rtl("خبر عاجل اليوم"));
        assert!(!is_rtl("Breaking news ঢাকা"));
    }
}
