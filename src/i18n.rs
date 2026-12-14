//! Languages Syndicate can fetch stories in and write posts in.
//!
//! Each language knows its writing script (which picks the bundled card font) and the
//! Google News editions that actually return stories for it. Editions were checked live
//! on 2026-12-14: English only answers with a regional `hl` such as `en-US`, and Urdu and
//! Nepali have no Google News edition, so they can be posting languages but not fetch
//! languages.

/// Writing systems that have a bundled Noto font for social cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    /// Latin, Greek and Cyrillic (Noto Sans covers all three).
    Latin,
    Bengali,
    Devanagari,
    Arabic,
    Tamil,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    pub native: &'static str,
    pub script: Script,
    pub rtl: bool,
}

const fn lang(
    code: &'static str,
    name: &'static str,
    native: &'static str,
    script: Script,
    rtl: bool,
) -> Language {
    Language {
        code,
        name,
        native,
        script,
        rtl,
    }
}

/// Supported languages, in the order the UI lists them.
pub const LANGUAGES: &[Language] = &[
    lang("en", "English", "English", Script::Latin, false),
    lang("bn", "Bengali", "বাংলা", Script::Bengali, false),
    lang("hi", "Hindi", "हिन्दी", Script::Devanagari, false),
    lang("mr", "Marathi", "मराठी", Script::Devanagari, false),
    lang("ne", "Nepali", "नेपाली", Script::Devanagari, false),
    lang("ta", "Tamil", "தமிழ்", Script::Tamil, false),
    lang("ur", "Urdu", "اردو", Script::Arabic, true),
    lang("ar", "Arabic", "العربية", Script::Arabic, true),
    lang("es", "Spanish", "Español", Script::Latin, false),
    lang("fr", "French", "Français", Script::Latin, false),
    lang("pt", "Portuguese", "Português", Script::Latin, false),
    lang("de", "German", "Deutsch", Script::Latin, false),
    lang("it", "Italian", "Italiano", Script::Latin, false),
    lang("id", "Indonesian", "Bahasa Indonesia", Script::Latin, false),
    lang("ms", "Malay", "Bahasa Melayu", Script::Latin, false),
    lang("tr", "Turkish", "Türkçe", Script::Latin, false),
    lang("ru", "Russian", "Русский", Script::Latin, false),
];

/// A Google News edition: `hl`, `gl` and `ceid` query values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewsEdition {
    pub hl: &'static str,
    pub gl: &'static str,
    pub ceid: &'static str,
}

/// Countries Google News has an edition for in `lang`, as (code, English name).
pub fn edition_countries(lang: &str) -> Vec<(&'static str, &'static str)> {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or(lang)
        .to_ascii_lowercase();
    EDITIONS
        .iter()
        .filter(|(l, _)| *l == base)
        .map(|(_, e)| (e.gl, country_name(e.gl)))
        .collect()
}

pub fn country_name(code: &str) -> &'static str {
    match code {
        "BD" => "Bangladesh",
        "IN" => "India",
        "PK" => "Pakistan",
        "US" => "United States",
        "GB" => "United Kingdom",
        "MY" => "Malaysia",
        "NG" => "Nigeria",
        "EG" => "Egypt",
        "SA" => "Saudi Arabia",
        "AE" => "UAE",
        "ES" => "Spain",
        "MX" => "Mexico",
        "FR" => "France",
        "BR" => "Brazil",
        "DE" => "Germany",
        "IT" => "Italy",
        "ID" => "Indonesia",
        "TR" => "Turkey",
        "RU" => "Russia",
        "NP" => "Nepal",
        _ => "Other",
    }
}

/// (language, edition). The first edition listed for a language is its default.
const EDITIONS: &[(&str, NewsEdition)] = &[
    (
        "en",
        NewsEdition {
            hl: "en-US",
            gl: "US",
            ceid: "US:en",
        },
    ),
    (
        "en",
        NewsEdition {
            hl: "en-GB",
            gl: "GB",
            ceid: "GB:en",
        },
    ),
    (
        "en",
        NewsEdition {
            hl: "en-IN",
            gl: "IN",
            ceid: "IN:en",
        },
    ),
    (
        "en",
        NewsEdition {
            hl: "en-PK",
            gl: "PK",
            ceid: "PK:en",
        },
    ),
    (
        "en",
        NewsEdition {
            hl: "en-MY",
            gl: "MY",
            ceid: "MY:en",
        },
    ),
    (
        "en",
        NewsEdition {
            hl: "en-NG",
            gl: "NG",
            ceid: "NG:en",
        },
    ),
    (
        "bn",
        NewsEdition {
            hl: "bn",
            gl: "BD",
            ceid: "BD:bn",
        },
    ),
    (
        "bn",
        NewsEdition {
            hl: "bn",
            gl: "IN",
            ceid: "IN:bn",
        },
    ),
    (
        "hi",
        NewsEdition {
            hl: "hi",
            gl: "IN",
            ceid: "IN:hi",
        },
    ),
    (
        "mr",
        NewsEdition {
            hl: "mr",
            gl: "IN",
            ceid: "IN:mr",
        },
    ),
    (
        "ta",
        NewsEdition {
            hl: "ta",
            gl: "IN",
            ceid: "IN:ta",
        },
    ),
    (
        "ar",
        NewsEdition {
            hl: "ar",
            gl: "EG",
            ceid: "EG:ar",
        },
    ),
    (
        "ar",
        NewsEdition {
            hl: "ar",
            gl: "SA",
            ceid: "SA:ar",
        },
    ),
    (
        "ar",
        NewsEdition {
            hl: "ar",
            gl: "AE",
            ceid: "AE:ar",
        },
    ),
    (
        "es",
        NewsEdition {
            hl: "es",
            gl: "ES",
            ceid: "ES:es",
        },
    ),
    (
        "es",
        NewsEdition {
            hl: "es-419",
            gl: "MX",
            ceid: "MX:es-419",
        },
    ),
    (
        "fr",
        NewsEdition {
            hl: "fr",
            gl: "FR",
            ceid: "FR:fr",
        },
    ),
    (
        "pt",
        NewsEdition {
            hl: "pt-BR",
            gl: "BR",
            ceid: "BR:pt-419",
        },
    ),
    (
        "de",
        NewsEdition {
            hl: "de",
            gl: "DE",
            ceid: "DE:de",
        },
    ),
    (
        "it",
        NewsEdition {
            hl: "it",
            gl: "IT",
            ceid: "IT:it",
        },
    ),
    (
        "id",
        NewsEdition {
            hl: "id",
            gl: "ID",
            ceid: "ID:id",
        },
    ),
    (
        "ms",
        NewsEdition {
            hl: "ms-MY",
            gl: "MY",
            ceid: "MY:ms",
        },
    ),
    (
        "tr",
        NewsEdition {
            hl: "tr",
            gl: "TR",
            ceid: "TR:tr",
        },
    ),
    (
        "ru",
        NewsEdition {
            hl: "ru",
            gl: "RU",
            ceid: "RU:ru",
        },
    ),
];

/// Looks a language up by ISO code (`bn`, `en-US` and `EN` all work).
pub fn language(code: &str) -> Option<&'static Language> {
    let base = code.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    LANGUAGES.iter().find(|l| l.code == base)
}

/// English display name for a code, or the code itself when unknown.
pub fn language_name(code: &str) -> String {
    language(code)
        .map(|l| l.name.to_string())
        .unwrap_or_else(|| code.trim().to_string())
}

/// Whether Google News can be searched in this language.
pub fn can_fetch(code: &str) -> bool {
    news_edition(code, "").is_some()
}

/// The Google News edition to search for `language`, preferring the niche's country.
/// Falls back to the language's default edition, or `None` when Google News has none.
pub fn news_edition(language_code: &str, country: &str) -> Option<NewsEdition> {
    let base = language(language_code)?.code;
    let country = country.trim().to_ascii_uppercase();
    let mut candidates = EDITIONS.iter().filter(|(l, _)| *l == base).map(|(_, e)| *e);
    let first = candidates.next()?;
    Some(
        std::iter::once(first)
            .chain(candidates)
            .find(|e| e.gl == country)
            .unwrap_or(first),
    )
}

/// The languages a niche searches in: its chosen list, or else its posting language.
/// Languages without a Google News edition are dropped.
pub fn effective_fetch_languages(fetch: &[String], target: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chosen = if fetch.is_empty() {
        vec![target.to_string()]
    } else {
        fetch.to_vec()
    };
    for code in chosen {
        if let Some(l) = language(&code)
            && can_fetch(l.code)
            && !out.iter().any(|c| c == l.code)
        {
            out.push(l.code.to_string());
        }
    }
    out
}

/// Which script a character belongs to, for characters that need a non-Latin font.
pub fn char_script(c: char) -> Option<Script> {
    match c {
        '\u{0980}'..='\u{09FF}' => Some(Script::Bengali),
        '\u{0900}'..='\u{097F}' | '\u{A8E0}'..='\u{A8FF}' => Some(Script::Devanagari),
        '\u{0600}'..='\u{06FF}'
        | '\u{0750}'..='\u{077F}'
        | '\u{08A0}'..='\u{08FF}'
        | '\u{FB50}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}' => Some(Script::Arabic),
        '\u{0B80}'..='\u{0BFF}' => Some(Script::Tamil),
        _ => None,
    }
}

/// Non-Latin scripts present in `text`, in first-seen order.
pub fn scripts_in(text: &str) -> Vec<Script> {
    let mut out = Vec::new();
    for script in text.chars().filter_map(char_script) {
        if !out.contains(&script) {
            out.push(script);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_uses_regional_hl() {
        let us = news_edition("en", "US").unwrap();
        assert_eq!((us.hl, us.ceid), ("en-US", "US:en"));
        // No BD English edition: fall back to the default instead of an empty feed.
        assert_eq!(news_edition("en", "BD").unwrap().ceid, "US:en");
        assert_eq!(news_edition("en-IN", "IN").unwrap().ceid, "IN:en");
    }

    #[test]
    fn country_preference_and_missing_editions() {
        assert_eq!(news_edition("bn", "IN").unwrap().ceid, "IN:bn");
        assert_eq!(news_edition("bn", "US").unwrap().ceid, "BD:bn");
        assert!(news_edition("ur", "PK").is_none());
        assert!(!can_fetch("ne"));
        assert!(news_edition("xx", "US").is_none());
    }

    #[test]
    fn fetch_languages_default_to_target_and_dedupe() {
        assert_eq!(effective_fetch_languages(&[], "bn"), vec!["bn"]);
        let chosen = vec!["en-US".into(), "bn".into(), "en".into(), "ur".into()];
        assert_eq!(effective_fetch_languages(&chosen, "bn"), vec!["en", "bn"]);
    }

    #[test]
    fn detects_scripts() {
        assert_eq!(
            scripts_in("Dhaka ঢাকা दिल्ली"),
            vec![Script::Bengali, Script::Devanagari]
        );
        assert_eq!(
            scripts_in("اردو and தமிழ்"),
            vec![Script::Arabic, Script::Tamil]
        );
        assert!(scripts_in("Plain English").is_empty());
    }
}
