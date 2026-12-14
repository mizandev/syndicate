//! Cross-outlet fuzzy story deduplication, ported from
//! `echosphere/legacy/python/src/news_bot/dedupe.py`.
//!
//! Titles are compared with a token-set ratio (RapidFuzz `token_set_ratio` semantics):
//! word order and extra words on one side do not hurt the score, so
//! "Govt announces 5,000 teacher posts" and "5,000 teacher posts announced by govt - Daily Star"
//! group together. Low-signal words (generic Bengali news connectors plus the niche's own
//! topic keywords, which every article in its feed shares) are removed before scoring.

use std::collections::BTreeSet;

/// Echosphere's tuned default (0-100).
pub const DEFAULT_DUPLICATE_THRESHOLD: f64 = 82.0;

/// Generic Bengali connector words that appear in most local headlines and carry
/// almost no story-specific signal.
const GENERIC_BN_STOPWORDS: &[&str] = &[
    "পুলিশ",
    "গ্রেফতার",
    "দাবি",
    "ঘটনা",
    "মানববন্ধন",
    "থানা",
    "এলাকায়",
    "উপজেলায়",
    "জেলায়",
    "আটক",
    "অভিযোগ",
    "মামলা",
];

/// Locative suffixes attached to Bengali place names (e.g. গাইবান্ধা -> গাইবান্ধায়).
const LOCATIVE_SUFFIXES: &[&str] = &["য়", "ে", "তে"];

/// Builds the scoring stopword set from the generic list and a niche's topic keywords
/// (each keyword's words plus their Bengali locative forms).
pub fn build_stopwords(topic_keywords: &[String]) -> BTreeSet<String> {
    let mut words: BTreeSet<String> = GENERIC_BN_STOPWORDS.iter().map(|w| w.to_string()).collect();
    for keyword in topic_keywords {
        for word in tokenize(keyword) {
            for suffix in LOCATIVE_SUFFIXES {
                words.insert(format!("{word}{suffix}"));
            }
            words.insert(word);
        }
    }
    words
}

/// Strips a trailing outlet name ("Headline - Outlet", "Headline | Outlet").
pub fn normalize_title(title: &str) -> &str {
    let mut title = title.trim();
    for sep in [" - ", " | ", " — ", " – "] {
        if let Some((head, _)) = title.rsplit_once(sep)
            && !head.trim().is_empty()
        {
            title = head.trim();
        }
    }
    title
}

/// Lowercases and splits on anything that is not a letter, digit or combining mark,
/// so Bengali vowel signs stay attached to their words.
fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || is_combining_mark(c)))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn is_combining_mark(c: char) -> bool {
    // Bengali block vowel signs, virama, nukta, etc. are not alphanumeric in Rust's tables
    // for every code point; keep the whole Bengali block plus general combining marks.
    matches!(c as u32, 0x0980..=0x09FF | 0x0300..=0x036F | 0x200C | 0x200D)
}

fn scoring_tokens(title: &str, stopwords: &BTreeSet<String>) -> BTreeSet<String> {
    tokenize(normalize_title(title))
        .into_iter()
        .filter(|t| !stopwords.contains(t))
        .collect()
}

/// Indel similarity ratio (0-100) between two strings over Unicode scalar values,
/// equal to RapidFuzz `fuzz.ratio`.
fn ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let total = a.len() + b.len();
    if total == 0 {
        return 100.0;
    }
    // LCS length with a rolling row.
    let mut prev = vec![0usize; b.len() + 1];
    let mut curr = vec![0usize; b.len() + 1];
    for ca in &a {
        for (j, cb) in b.iter().enumerate() {
            curr[j + 1] = if ca == cb {
                prev[j] + 1
            } else {
                prev[j + 1].max(curr[j])
            };
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let lcs = prev[b.len()];
    200.0 * lcs as f64 / total as f64
}

fn join(tokens: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    tokens
        .into_iter()
        .map(|t| t.as_ref().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Token-set ratio (0-100) of two titles after normalization and stopword removal.
pub fn title_similarity(a: &str, b: &str, stopwords: &BTreeSet<String>) -> f64 {
    let ta = scoring_tokens(a, stopwords);
    let tb = scoring_tokens(b, stopwords);
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter: Vec<&String> = ta.intersection(&tb).collect();
    let diff_ab: Vec<&String> = ta.difference(&tb).collect();
    let diff_ba: Vec<&String> = tb.difference(&ta).collect();
    // One title's words are a subset of the other's.
    if !inter.is_empty() && (diff_ab.is_empty() || diff_ba.is_empty()) {
        return 100.0;
    }
    let sect = join(&inter);
    let ab = join(&diff_ab);
    let ba = join(&diff_ba);
    let combine = |extra: &str| {
        if sect.is_empty() {
            extra.to_string()
        } else {
            format!("{sect} {extra}")
        }
    };
    let sect_ab = combine(&ab);
    let sect_ba = combine(&ba);
    let mut best = ratio(&sect_ab, &sect_ba);
    if !sect.is_empty() {
        best = best.max(ratio(&sect, &sect_ab)).max(ratio(&sect, &sect_ba));
    }
    best
}

/// Returns the best-matching existing story `(id, score)` at or above `threshold`.
pub fn find_duplicate<'a>(
    title: &str,
    existing: impl IntoIterator<Item = (i64, &'a str)>,
    threshold: f64,
    stopwords: &BTreeSet<String>,
) -> Option<(i64, f64)> {
    let mut best: Option<(i64, f64)> = None;
    for (id, other) in existing {
        let score = title_similarity(title, other, stopwords);
        if score >= threshold && best.is_none_or(|(_, b)| score > b) {
            best = Some((id, score));
        }
    }
    best
}

/// Reads `dedupe.fuzzy_threshold`, accepting either 0-1 or 0-100 scales.
pub fn threshold_from_setting(raw: Option<&str>) -> f64 {
    match raw.and_then(|v| v.trim().parse::<f64>().ok()) {
        Some(v) if v > 0.0 && v <= 1.0 => v * 100.0,
        Some(v) if v > 1.0 && v <= 100.0 => v,
        _ => DEFAULT_DUPLICATE_THRESHOLD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_matches_rapidfuzz_reference_values() {
        // fuzz.ratio("this is a test", "this is a test!") == 96.55...
        assert!((ratio("this is a test", "this is a test!") - 96.551_724).abs() < 0.001);
        assert_eq!(ratio("abc", "abc"), 100.0);
        assert_eq!(ratio("abc", "xyz"), 0.0);
    }

    #[test]
    fn reordered_titles_from_other_outlets_match() {
        let none = BTreeSet::new();
        let score = title_similarity(
            "Govt announces 5,000 new primary teacher posts - The Daily Star",
            "5,000 new primary teacher posts announced by govt | Prothom Alo",
            &none,
        );
        assert!(score >= DEFAULT_DUPLICATE_THRESHOLD, "{score}");
        let different = title_similarity(
            "Govt announces 5,000 new primary teacher posts",
            "Bank recruitment exam postponed after question leak",
            &none,
        );
        assert!(different < 50.0, "{different}");
    }

    #[test]
    fn niche_keywords_do_not_create_false_matches() {
        let stop = build_stopwords(&["BD Job".to_string()]);
        let a = "BD job circular: Sonali Bank officer recruitment";
        let b = "BD job circular: Railway attendant recruitment";
        let with = title_similarity(a, b, &stop);
        let without = title_similarity(a, b, &BTreeSet::new());
        assert!(with < without, "{with} vs {without}");
        assert!(with < DEFAULT_DUPLICATE_THRESHOLD);
    }

    #[test]
    fn bengali_titles_and_stopwords() {
        let stop = build_stopwords(&["গাইবান্ধা".to_string()]);
        assert!(stop.contains("গাইবান্ধায়"));
        let score = title_similarity(
            "গাইবান্ধায় মোটরসাইকেলের ধাক্কায় বৃদ্ধ নিহত - Daily Naya Diganta",
            "মোটরসাইকেলের ধাক্কায় বৃদ্ধ নিহত",
            &stop,
        );
        assert_eq!(score, 100.0);
    }

    #[test]
    fn picks_best_match_and_parses_threshold() {
        let none = BTreeSet::new();
        let existing = [
            (1, "Bank exam postponed"),
            (2, "Teacher posts announced by govt"),
        ];
        let hit = find_duplicate("Govt announces teacher posts", existing, 70.0, &none);
        assert_eq!(hit.map(|(id, _)| id), Some(2));
        assert_eq!(threshold_from_setting(Some("0.82")), 82.0);
        assert_eq!(threshold_from_setting(Some("85")), 85.0);
        assert_eq!(
            threshold_from_setting(Some("junk")),
            DEFAULT_DUPLICATE_THRESHOLD
        );
    }
}
