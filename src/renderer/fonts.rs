//! Noto fonts bundled into the binary so social cards look identical on every PC,
//! whatever fonts Windows has installed. Licensed under the SIL Open Font License 1.1
//! (see `assets/fonts/OFL.txt`).
//!
//! Only the scripts a card actually uses are embedded in its HTML, which keeps the
//! page the headless browser loads small.

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};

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
        Script::Latin => FontPair {
            family: "Syndicate Latin",
            regular: font!("NotoSans-Regular.ttf"),
            bold: font!("NotoSans-Bold.ttf"),
        },
        Script::Bengali => FontPair {
            family: "Syndicate Bengali",
            regular: font!("NotoSansBengali-Regular.ttf"),
            bold: font!("NotoSansBengali-Bold.ttf"),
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

/// `@font-face` rules plus the `font-family` stack for a card containing `text`.
/// Latin is always included (dates, brand names and outlet names are often Latin).
pub fn card_font_css(text: &str) -> (String, String) {
    let mut scripts = vec![Script::Latin];
    scripts.extend(scripts_in(text));

    let mut faces = String::new();
    let mut families = Vec::new();
    for script in scripts {
        let pair = fonts_for(script);
        for (weight, bytes) in [(400, pair.regular), (700, pair.bold)] {
            faces.push_str(&format!(
                "@font-face {{ font-family: '{}'; font-weight: {weight}; \
                 src: url(data:font/ttf;base64,{}) format('truetype'); }}\n",
                pair.family,
                BASE64.encode(bytes)
            ));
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
        if crate::i18n::char_script(c) == Some(Script::Arabic) {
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
        let (faces, family) = card_font_css("Plain headline");
        assert!(family.starts_with("'Syndicate Latin'"));
        assert!(!faces.contains("Syndicate Bengali"));

        let (faces, family) = card_font_css("ঢাকায় নতুন নিয়োগ");
        assert!(faces.contains("Syndicate Bengali"));
        assert!(family.contains("'Syndicate Bengali'"));
    }

    #[test]
    fn rtl_detection() {
        assert!(is_rtl("خبر عاجل اليوم"));
        assert!(!is_rtl("Breaking news ঢাকা"));
    }
}
