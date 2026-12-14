//! Languages Syndicate can fetch stories in and write posts in.
//!
//! Each language knows its writing script (which picks the bundled card font) and the
//! Google News editions that actually return stories for it. Editions were checked live
//! on 2026-12-14 by searching each one and reading the language of the feed it returned.
//! English only answers with a regional `hl` such as `en-US`. Urdu, Nepali, Persian,
//! Kannada, Swahili, Filipino and Danish have no Google News edition, so they can be
//! posting languages but not search languages.

/// Writing systems that have a bundled Noto font for social cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    /// Latin, Greek and Cyrillic (Noto Sans covers all three).
    Latin,
    Bengali,
    Devanagari,
    Arabic,
    Tamil,
    /// No bundled font (Chinese, Japanese, Korean, Thai, Hebrew, Telugu and others):
    /// cards use the fonts Windows already has for the script.
    Other,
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

/// How many languages at the start of [`LANGUAGES`] the UI shows before "More languages".
pub const COMMON_LANGUAGES: usize = 12;

/// Supported languages, in the order the UI lists them: the most widely used first.
#[rustfmt::skip]
pub const LANGUAGES: &[Language] = &[
    lang("en", "English", "English", Script::Latin, false),
    lang("bn", "Bengali", "বাংলা", Script::Bengali, false),
    lang("hi", "Hindi", "हिन्दी", Script::Devanagari, false),
    lang("ar", "Arabic", "العربية", Script::Arabic, true),
    lang("es", "Spanish", "Español", Script::Latin, false),
    lang("fr", "French", "Français", Script::Latin, false),
    lang("pt", "Portuguese", "Português", Script::Latin, false),
    lang("zh", "Chinese (Simplified)", "简体中文", Script::Other, false),
    lang("ru", "Russian", "Русский", Script::Latin, false),
    lang("id", "Indonesian", "Bahasa Indonesia", Script::Latin, false),
    lang("de", "German", "Deutsch", Script::Latin, false),
    lang("ja", "Japanese", "日本語", Script::Other, false),
    lang("zh-Hant", "Chinese (Traditional)", "繁體中文", Script::Other, false),
    lang("ko", "Korean", "한국어", Script::Other, false),
    lang("tr", "Turkish", "Türkçe", Script::Latin, false),
    lang("it", "Italian", "Italiano", Script::Latin, false),
    lang("vi", "Vietnamese", "Tiếng Việt", Script::Latin, false),
    lang("th", "Thai", "ไทย", Script::Other, false),
    lang("ms", "Malay", "Bahasa Melayu", Script::Latin, false),
    lang("ur", "Urdu", "اردو", Script::Arabic, true),
    lang("fa", "Persian", "فارسی", Script::Arabic, true),
    lang("ta", "Tamil", "தமிழ்", Script::Tamil, false),
    lang("te", "Telugu", "తెలుగు", Script::Other, false),
    lang("mr", "Marathi", "मराठी", Script::Devanagari, false),
    lang("gu", "Gujarati", "ગુજરાતી", Script::Other, false),
    lang("kn", "Kannada", "ಕನ್ನಡ", Script::Other, false),
    lang("ml", "Malayalam", "മലയാളം", Script::Other, false),
    lang("pa", "Punjabi", "ਪੰਜਾਬੀ", Script::Other, false),
    lang("ne", "Nepali", "नेपाली", Script::Devanagari, false),
    lang("he", "Hebrew", "עברית", Script::Other, true),
    lang("nl", "Dutch", "Nederlands", Script::Latin, false),
    lang("pl", "Polish", "Polski", Script::Latin, false),
    lang("uk", "Ukrainian", "Українська", Script::Latin, false),
    lang("ro", "Romanian", "Română", Script::Latin, false),
    lang("el", "Greek", "Ελληνικά", Script::Latin, false),
    lang("cs", "Czech", "Čeština", Script::Latin, false),
    lang("hu", "Hungarian", "Magyar", Script::Latin, false),
    lang("sv", "Swedish", "Svenska", Script::Latin, false),
    lang("sk", "Slovak", "Slovenčina", Script::Latin, false),
    lang("bg", "Bulgarian", "Български", Script::Latin, false),
    lang("sr", "Serbian", "Српски", Script::Latin, false),
    lang("sl", "Slovenian", "Slovenščina", Script::Latin, false),
    lang("lt", "Lithuanian", "Lietuvių", Script::Latin, false),
    lang("lv", "Latvian", "Latviešu", Script::Latin, false),
    lang("et", "Estonian", "Eesti", Script::Latin, false),
    lang("fi", "Finnish", "Suomi", Script::Latin, false),
    lang("no", "Norwegian", "Norsk", Script::Latin, false),
    lang("da", "Danish", "Dansk", Script::Latin, false),
    lang("sw", "Swahili", "Kiswahili", Script::Latin, false),
    lang("fil", "Filipino", "Filipino", Script::Latin, false),
];

/// A Google News edition: `hl`, `gl` and `ceid` query values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewsEdition {
    pub hl: &'static str,
    pub gl: &'static str,
    pub ceid: &'static str,
}

const fn ed(hl: &'static str, gl: &'static str, ceid: &'static str) -> NewsEdition {
    NewsEdition { hl, gl, ceid }
}

/// (language, edition). The first edition listed for a language is its default.
#[rustfmt::skip]
const EDITIONS: &[(&str, NewsEdition)] = &[
    ("en", ed("en-US", "US", "US:en")),
    ("en", ed("en-GB", "GB", "GB:en")),
    ("en", ed("en-IN", "IN", "IN:en")),
    ("en", ed("en-PK", "PK", "PK:en")),
    ("en", ed("en-MY", "MY", "MY:en")),
    ("en", ed("en-NG", "NG", "NG:en")),
    ("en", ed("en-AU", "AU", "AU:en")),
    ("en", ed("en-CA", "CA", "CA:en")),
    ("en", ed("en-SG", "SG", "SG:en")),
    ("en", ed("en-PH", "PH", "PH:en")),
    ("en", ed("en-ZA", "ZA", "ZA:en")),
    ("en", ed("en-KE", "KE", "KE:en")),
    ("en", ed("en-IE", "IE", "IE:en")),
    ("en", ed("en-NZ", "NZ", "NZ:en")),
    ("bn", ed("bn", "BD", "BD:bn")),
    ("bn", ed("bn", "IN", "IN:bn")),
    ("hi", ed("hi", "IN", "IN:hi")),
    ("ar", ed("ar", "EG", "EG:ar")),
    ("ar", ed("ar", "SA", "SA:ar")),
    ("ar", ed("ar", "AE", "AE:ar")),
    ("ar", ed("ar", "LB", "LB:ar")),
    ("ar", ed("ar", "MA", "MA:ar")),
    ("es", ed("es", "ES", "ES:es")),
    ("es", ed("es-419", "MX", "MX:es-419")),
    ("es", ed("es-419", "AR", "AR:es-419")),
    ("es", ed("es-419", "CO", "CO:es-419")),
    ("es", ed("es-419", "US", "US:es-419")),
    ("fr", ed("fr", "FR", "FR:fr")),
    ("fr", ed("fr-CA", "CA", "CA:fr")),
    ("fr", ed("fr", "BE", "BE:fr")),
    ("fr", ed("fr", "CH", "CH:fr")),
    ("fr", ed("fr", "SN", "SN:fr")),
    ("pt", ed("pt-BR", "BR", "BR:pt-419")),
    ("pt", ed("pt-PT", "PT", "PT:pt-150")),
    ("zh", ed("zh-CN", "CN", "CN:zh-Hans")),
    ("zh-Hant", ed("zh-TW", "TW", "TW:zh-Hant")),
    ("zh-Hant", ed("zh-HK", "HK", "HK:zh-Hant")),
    ("ru", ed("ru", "RU", "RU:ru")),
    ("id", ed("id", "ID", "ID:id")),
    ("de", ed("de", "DE", "DE:de")),
    ("de", ed("de", "AT", "AT:de")),
    ("de", ed("de", "CH", "CH:de")),
    ("ja", ed("ja", "JP", "JP:ja")),
    ("ko", ed("ko", "KR", "KR:ko")),
    ("tr", ed("tr", "TR", "TR:tr")),
    ("it", ed("it", "IT", "IT:it")),
    ("vi", ed("vi", "VN", "VN:vi")),
    ("th", ed("th", "TH", "TH:th")),
    ("ms", ed("ms-MY", "MY", "MY:ms")),
    ("ta", ed("ta", "IN", "IN:ta")),
    ("ta", ed("ta", "LK", "LK:ta")),
    ("ta", ed("ta", "SG", "SG:ta")),
    ("te", ed("te", "IN", "IN:te")),
    ("mr", ed("mr", "IN", "IN:mr")),
    ("gu", ed("gu", "IN", "IN:gu")),
    ("ml", ed("ml", "IN", "IN:ml")),
    ("pa", ed("pa", "IN", "IN:pa")),
    ("he", ed("he", "IL", "IL:he")),
    ("nl", ed("nl", "NL", "NL:nl")),
    ("nl", ed("nl", "BE", "BE:nl")),
    ("pl", ed("pl", "PL", "PL:pl")),
    ("uk", ed("uk", "UA", "UA:uk")),
    ("ro", ed("ro", "RO", "RO:ro")),
    ("el", ed("el", "GR", "GR:el")),
    ("cs", ed("cs", "CZ", "CZ:cs")),
    ("hu", ed("hu", "HU", "HU:hu")),
    ("sv", ed("sv", "SE", "SE:sv")),
    ("sk", ed("sk", "SK", "SK:sk")),
    ("bg", ed("bg", "BG", "BG:bg")),
    ("sr", ed("sr", "RS", "RS:sr")),
    ("sl", ed("sl", "SI", "SI:sl")),
    ("lt", ed("lt", "LT", "LT:lt")),
    ("lv", ed("lv", "LV", "LV:lv")),
    ("et", ed("et", "EE", "EE:et")),
    ("fi", ed("fi", "FI", "FI:fi")),
    ("no", ed("no", "NO", "NO:no")),
];

/// Countries Google News has an edition for in `lang`, as (code, English name).
pub fn edition_countries(lang: &str) -> Vec<(&'static str, &'static str)> {
    let Some(base) = language(lang).map(|l| l.code) else {
        return Vec::new();
    };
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
        "NP" => "Nepal",
        "LK" => "Sri Lanka",
        "US" => "United States",
        "GB" => "United Kingdom",
        "IE" => "Ireland",
        "CA" => "Canada",
        "AU" => "Australia",
        "NZ" => "New Zealand",
        "SG" => "Singapore",
        "MY" => "Malaysia",
        "PH" => "Philippines",
        "ID" => "Indonesia",
        "VN" => "Vietnam",
        "TH" => "Thailand",
        "CN" => "China",
        "TW" => "Taiwan",
        "HK" => "Hong Kong",
        "JP" => "Japan",
        "KR" => "South Korea",
        "NG" => "Nigeria",
        "KE" => "Kenya",
        "ZA" => "South Africa",
        "SN" => "Senegal",
        "EG" => "Egypt",
        "SA" => "Saudi Arabia",
        "AE" => "UAE",
        "LB" => "Lebanon",
        "MA" => "Morocco",
        "IL" => "Israel",
        "TR" => "Turkey",
        "ES" => "Spain",
        "MX" => "Mexico",
        "AR" => "Argentina",
        "CO" => "Colombia",
        "BR" => "Brazil",
        "PT" => "Portugal",
        "FR" => "France",
        "BE" => "Belgium",
        "CH" => "Switzerland",
        "DE" => "Germany",
        "AT" => "Austria",
        "NL" => "Netherlands",
        "IT" => "Italy",
        "PL" => "Poland",
        "CZ" => "Czechia",
        "SK" => "Slovakia",
        "SI" => "Slovenia",
        "HU" => "Hungary",
        "RO" => "Romania",
        "BG" => "Bulgaria",
        "RS" => "Serbia",
        "GR" => "Greece",
        "UA" => "Ukraine",
        "RU" => "Russia",
        "SE" => "Sweden",
        "NO" => "Norway",
        "FI" => "Finland",
        "EE" => "Estonia",
        "LV" => "Latvia",
        "LT" => "Lithuania",
        _ => "Other",
    }
}

/// Countries to try, in order, when a language has no edition for the niche's country:
/// a Bangladesh niche searching English gets the India edition rather than the US one.
fn nearby_countries(country: &str) -> &'static [&'static str] {
    match country {
        "BD" | "NP" | "LK" | "BT" | "MV" => &["IN"],
        "QA" | "KW" | "BH" | "OM" | "YE" => &["AE", "SA"],
        "JO" | "SY" | "IQ" | "PS" => &["LB", "SA"],
        "DZ" | "TN" | "LY" => &["MA", "EG"],
        "CL" | "PE" | "VE" | "EC" | "UY" | "BO" | "PY" => &["AR", "CO", "MX"],
        "GT" | "HN" | "SV" | "NI" | "CR" | "PA" | "CU" | "DO" => &["MX", "CO"],
        "LU" | "MC" => &["FR", "BE"],
        "LI" => &["CH", "AT"],
        "MO" => &["HK"],
        "BN" => &["MY"],
        "TZ" | "UG" | "RW" => &["KE"],
        "GH" => &["NG"],
        _ => &[],
    }
}

/// Looks a language up by code. `bn`, `en-US`, `EN`, `zh-TW` (Traditional Chinese),
/// `iw` (Hebrew) and `nb` (Norwegian) all work.
pub fn language(code: &str) -> Option<&'static Language> {
    let code = code.trim();
    if let Some(l) = LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(code)) {
        return Some(l);
    }
    let lower = code.to_ascii_lowercase().replace('_', "-");
    let base = lower.split('-').next()?;
    let traditional = lower
        .split('-')
        .skip(1)
        .any(|part| matches!(part, "hant" | "tw" | "hk" | "mo"));
    let canonical = match base {
        "zh" if traditional => "zh-Hant",
        "iw" => "he",
        "nb" | "nn" => "no",
        "tl" => "fil",
        "in" => "id",
        other => other,
    };
    LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(canonical))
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

/// The Google News edition to search for `language`, preferring the niche's country,
/// then a nearby country. Falls back to the language's default edition, or `None` when
/// Google News has none.
pub fn news_edition(language_code: &str, country: &str) -> Option<NewsEdition> {
    let base = language(language_code)?.code;
    let country = country.trim().to_ascii_uppercase();
    let editions: Vec<NewsEdition> = EDITIONS
        .iter()
        .filter(|(l, _)| *l == base)
        .map(|(_, e)| *e)
        .collect();
    let first = *editions.first()?;
    std::iter::once(country.as_str())
        .chain(nearby_countries(&country).iter().copied())
        .find_map(|c| editions.iter().find(|e| e.gl == c).copied())
        .or(Some(first))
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

/// Whether a character belongs to a right-to-left script (Arabic or Hebrew).
pub fn is_rtl_char(c: char) -> bool {
    char_script(c) == Some(Script::Arabic)
        || matches!(c, '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}')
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

/// Alphabets used to tell which language a search term is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alphabet {
    Latin,
    Cyrillic,
    Greek,
    Arabic,
    Hebrew,
    Devanagari,
    Bengali,
    Gurmukhi,
    Gujarati,
    Tamil,
    Telugu,
    Kannada,
    Malayalam,
    Thai,
    Hangul,
    Kana,
    Han,
}

fn alphabet(c: char) -> Option<Alphabet> {
    use Alphabet::*;
    Some(match c {
        'a'..='z' | 'A'..='Z' => Latin,
        '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}' if c.is_alphabetic() => Latin,
        '\u{0400}'..='\u{04FF}' => Cyrillic,
        '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}' => Greek,
        '\u{0590}'..='\u{05FF}' => Hebrew,
        '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' => Arabic,
        '\u{0900}'..='\u{097F}' => Devanagari,
        '\u{0980}'..='\u{09FF}' => Bengali,
        '\u{0A00}'..='\u{0A7F}' => Gurmukhi,
        '\u{0A80}'..='\u{0AFF}' => Gujarati,
        '\u{0B80}'..='\u{0BFF}' => Tamil,
        '\u{0C00}'..='\u{0C7F}' => Telugu,
        '\u{0C80}'..='\u{0CFF}' => Kannada,
        '\u{0D00}'..='\u{0D7F}' => Malayalam,
        '\u{0E00}'..='\u{0E7F}' => Thai,
        '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' => Hangul,
        '\u{3040}'..='\u{30FF}' => Kana,
        '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' => Han,
        _ => return None,
    })
}

/// The alphabet a language is normally written in.
fn home_alphabet(code: &str) -> Alphabet {
    use Alphabet::*;
    match code {
        "ru" | "uk" | "bg" | "sr" => Cyrillic,
        "el" => Greek,
        "ar" | "ur" | "fa" => Arabic,
        "he" => Hebrew,
        "hi" | "mr" | "ne" => Devanagari,
        "bn" => Bengali,
        "pa" => Gurmukhi,
        "gu" => Gujarati,
        "ta" => Tamil,
        "te" => Telugu,
        "kn" => Kannada,
        "ml" => Malayalam,
        "th" => Thai,
        "ko" => Hangul,
        "ja" => Kana,
        "zh" | "zh-Hant" => Han,
        _ => Latin,
    }
}

/// Letters that only (or mostly) one language uses, checked in this order.
const LATIN_MARKERS: &[(&str, &str)] = &[
    ("vi", "ơưđạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ"),
    ("tr", "ığ"),
    ("pl", "łąęśźżńć"),
    ("cs", "řěů"),
    ("ro", "țșţş"),
    ("hu", "őű"),
    ("de", "ß"),
    ("es", "ñ¿¡"),
    ("pt", "ãõ"),
    ("lv", "āēīķļņģ"),
    ("lt", "ėįų"),
    ("fr", "œçèêë"),
    ("no", "æø"),
];

/// Best guess at the language a search term is written in, and whether the guess is
/// certain. Alphabets used by one language (Bengali, Thai, Korean, Greek...) are certain.
/// Shared ones (Latin, Cyrillic, Arabic, Devanagari, Chinese characters) prefer a hinted
/// language that uses the alphabet, such as the niche's posting language, then the
/// alphabet's most common language; the AI confirms those when it translates.
pub fn guess_language(text: &str, hints: &[&str]) -> (&'static str, bool) {
    use Alphabet::*;
    let mut counts: Vec<(Alphabet, usize)> = Vec::new();
    for a in text.chars().filter_map(alphabet) {
        match counts.iter_mut().find(|(seen, _)| *seen == a) {
            Some((_, n)) => *n += 1,
            None => counts.push((a, 1)),
        }
    }
    let first_hint = || {
        hints
            .iter()
            .find_map(|h| language(h))
            .map_or("en", |l| l.code)
    };
    if counts.is_empty() {
        return (first_hint(), false);
    }
    // Any other alphabet wins over Latin, which is often just a brand or an acronym.
    let main = if counts.iter().any(|(a, _)| *a == Kana) {
        Kana
    } else {
        counts
            .iter()
            .filter(|(a, _)| *a != Latin)
            .max_by_key(|(_, n)| *n)
            .map_or(Latin, |(a, _)| *a)
    };
    let lower = text.to_lowercase();
    let contains_any = |letters: &str| letters.chars().any(|c| lower.contains(c));
    let hinted = |alpha: Alphabet| {
        hints
            .iter()
            .filter_map(|h| language(h))
            .find(|l| home_alphabet(l.code) == alpha)
            .map(|l| l.code)
    };
    match main {
        Latin => {
            let marked = LATIN_MARKERS
                .iter()
                .find(|(_, letters)| contains_any(letters))
                .and_then(|(code, _)| language(code))
                .map(|l| l.code);
            (marked.or_else(|| hinted(Latin)).unwrap_or("en"), false)
        }
        Cyrillic if contains_any("іїєґ") => ("uk", true),
        Cyrillic if contains_any("ђјљњћџ") => ("sr", true),
        Cyrillic => (hinted(Cyrillic).unwrap_or("ru"), false),
        Arabic if contains_any("ٹڈڑںے") => ("ur", true),
        Arabic => (hinted(Arabic).unwrap_or("ar"), false),
        Devanagari => (hinted(Devanagari).unwrap_or("hi"), false),
        Han => (hinted(Han).unwrap_or("zh"), false),
        Greek => ("el", true),
        Hebrew => ("he", true),
        Bengali => ("bn", true),
        Gurmukhi => ("pa", true),
        Gujarati => ("gu", true),
        Tamil => ("ta", true),
        Telugu => ("te", true),
        Kannada => ("kn", true),
        Malayalam => ("ml", true),
        Thai => ("th", true),
        Hangul => ("ko", true),
        Kana => ("ja", true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_uses_regional_hl() {
        let us = news_edition("en", "US").unwrap();
        assert_eq!((us.hl, us.ceid), ("en-US", "US:en"));
        // No BD English edition: the nearest one is India's, not the US default.
        assert_eq!(news_edition("en", "BD").unwrap().ceid, "IN:en");
        assert_eq!(news_edition("en", "FR").unwrap().ceid, "US:en");
        assert_eq!(news_edition("en-IN", "IN").unwrap().ceid, "IN:en");
    }

    #[test]
    fn country_preference_and_missing_editions() {
        assert_eq!(news_edition("bn", "IN").unwrap().ceid, "IN:bn");
        assert_eq!(news_edition("bn", "US").unwrap().ceid, "BD:bn");
        assert!(news_edition("ur", "PK").is_none());
        assert!(!can_fetch("ne"));
        assert!(news_edition("xx", "US").is_none());
        assert_eq!(news_edition("es", "CL").unwrap().ceid, "AR:es-419");
    }

    #[test]
    fn world_languages_have_editions() {
        for code in [
            "zh", "zh-Hant", "ja", "ko", "th", "vi", "he", "te", "ml", "uk", "pl",
        ] {
            assert!(can_fetch(code), "{code} should have a Google News edition");
        }
        assert_eq!(news_edition("zh-TW", "").unwrap().ceid, "TW:zh-Hant");
        assert_eq!(news_edition("zh", "").unwrap().ceid, "CN:zh-Hans");
        assert_eq!(language("iw").unwrap().code, "he");
        assert_eq!(language("zh-Hans").unwrap().code, "zh");
        assert_eq!(language("nb-NO").unwrap().code, "no");
        assert_eq!(
            edition_countries("zh-Hant"),
            vec![("TW", "Taiwan"), ("HK", "Hong Kong")]
        );
    }

    #[test]
    fn fetch_languages_default_to_target_and_dedupe() {
        assert_eq!(effective_fetch_languages(&[], "bn"), vec!["bn"]);
        let chosen = vec!["en-US".into(), "bn".into(), "en".into(), "ur".into()];
        assert_eq!(effective_fetch_languages(&chosen, "bn"), vec!["en", "bn"]);
    }

    #[test]
    fn guesses_the_language_of_a_term() {
        assert_eq!(guess_language("Job Syndicate BD", &["bn"]), ("en", false));
        assert_eq!(guess_language("চাকরির খবর BD", &["en"]), ("bn", true));
        assert_eq!(
            guess_language("\"নিয়োগ বিজ্ঞপ্তি\" OR job", &[]),
            ("bn", true)
        );
        assert_eq!(guess_language("lowongan kerja", &["id"]), ("id", false));
        assert_eq!(guess_language("empleo público", &["en"]), ("en", false));
        assert_eq!(
            guess_language("oferta de empleo en España", &[]),
            ("es", false)
        );
        assert_eq!(guess_language("việc làm", &[]), ("vi", false));
        assert_eq!(guess_language("робота в Україні", &[]), ("uk", true));
        assert_eq!(guess_language("работа", &["bg"]), ("bg", false));
        assert_eq!(guess_language("نوکری کی خبریں", &[]), ("ur", true));
        assert_eq!(guess_language("وظائف", &[]), ("ar", false));
        assert_eq!(guess_language("नोकरी", &["mr"]), ("mr", false));
        assert_eq!(guess_language("求人情報", &[]), ("zh", false));
        assert_eq!(guess_language("求人のニュース", &[]), ("ja", true));
        assert_eq!(guess_language("채용 공고", &[]), ("ko", true));
        assert_eq!(guess_language("งาน", &[]), ("th", true));
        assert_eq!(guess_language("2026", &["fr"]), ("fr", false));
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
        assert!(is_rtl_char('ש') && is_rtl_char('ع') && !is_rtl_char('a'));
    }
}
