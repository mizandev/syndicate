//! Script-based Bengali / English detection, ported from `echosphere/src/ai/languageDetector.ts`.
//! Runs in microseconds so it can gate LLM calls without spending quota.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedLanguage {
    Bengali,
    English,
    Unknown,
}

impl DetectedLanguage {
    pub fn iso_code(self) -> &'static str {
        match self {
            Self::Bengali => "bn",
            Self::English => "en",
            Self::Unknown => "unknown",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Bengali => "Bengali",
            Self::English => "English",
            Self::Unknown => "an unknown language",
        }
    }
}

/// Classifies text by counting Bengali-block (U+0980–U+09FF) versus Latin letters.
pub fn detect_language(text: &str) -> DetectedLanguage {
    let mut bn = 0usize;
    let mut en = 0usize;
    for c in text.chars() {
        if ('\u{0980}'..='\u{09FF}').contains(&c) {
            bn += 1;
        } else if c.is_ascii_alphabetic() {
            en += 1;
        }
    }
    if bn >= 5 || (bn > 0 && bn as f64 >= en as f64 * 0.15) {
        return DetectedLanguage::Bengali;
    }
    if en > 10 && bn == 0 {
        return DetectedLanguage::English;
    }
    if bn > 0 && bn >= en {
        return DetectedLanguage::Bengali;
    }
    if en > 0 {
        return DetectedLanguage::English;
    }
    DetectedLanguage::Unknown
}

/// Human-readable name for a niche's ISO language code.
pub fn language_name(iso: &str) -> &str {
    match iso.trim().to_ascii_lowercase().as_str() {
        "bn" => "Bengali",
        "en" => "English",
        "hi" => "Hindi",
        "ur" => "Urdu",
        "ar" => "Arabic",
        "es" => "Spanish",
        "fr" => "French",
        _ => iso,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_scripts_like_echosphere() {
        assert_eq!(
            detect_language("৫ হাজার শিক্ষক নিয়োগ"),
            DetectedLanguage::Bengali
        );
        assert_eq!(
            detect_language("Government announces 5,000 teacher posts"),
            DetectedLanguage::English
        );
        // A Bengali headline quoting an English acronym is still Bengali.
        assert_eq!(
            detect_language("BCS পরীক্ষার ফল প্রকাশ করেছে PSC"),
            DetectedLanguage::Bengali
        );
        assert_eq!(detect_language("12345 !!"), DetectedLanguage::Unknown);
        assert_eq!(language_name("bn"), "Bengali");
    }
}
