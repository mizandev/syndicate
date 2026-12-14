//! Publish dates. Google News `pubDate` is sometimes when Google indexed or last saw the
//! story, not when the publisher released it. Each article's own date (JSON-LD,
//! `article:published_time`, `<time datetime>`) is compared with the feed's, and one
//! consistent UTC timestamp is stored.

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeDelta, Utc};

/// A date and whether it carried its own time zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Parsed {
    Zoned(DateTime<FixedOffset>),
    /// No offset given ("2026-09-05 18:42"): the instant depends on the site's time zone.
    Local(NaiveDateTime),
}

/// Seconds since 1970 for sorting. Times without a zone are read as Bangladesh time
/// (+06:00), close enough for ordering a list.
pub fn sort_timestamp(raw: &str) -> Option<i64> {
    match parse(raw)? {
        Parsed::Zoned(d) => Some(d.timestamp()),
        Parsed::Local(n) => Some(n.and_utc().timestamp() - 6 * 3600),
    }
}

pub fn parse(raw: &str) -> Option<Parsed> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(raw) {
        return Some(Parsed::Zoned(d));
    }
    if let Ok(d) = DateTime::parse_from_rfc2822(raw) {
        return Some(Parsed::Zoned(d));
    }
    for f in [
        "%Y-%m-%dT%H:%M:%S%z",
        "%Y-%m-%d %H:%M:%S%z",
        "%Y-%m-%dT%H:%M%z",
        "%Y-%m-%dT%H:%M:%S%.f%z",
    ] {
        if let Ok(d) = DateTime::parse_from_str(raw, f) {
            return Some(Parsed::Zoned(d));
        }
    }
    for f in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        if let Ok(d) = NaiveDateTime::parse_from_str(raw, f) {
            return Some(Parsed::Local(d));
        }
    }
    if let Some(d) = raw
        .get(..10)
        .and_then(|head| NaiveDate::parse_from_str(head, "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0))
    {
        return Some(Parsed::Local(d));
    }
    parse_written(raw).map(Parsed::Local)
}

/// Dates as sites print them: "12:43 pm, 8 June 2023, Thu", "June 8, 2023 12:43",
/// "৮ জুন ২০২৩, ১২:৪৩". Read as the site's local time.
fn parse_written(raw: &str) -> Option<NaiveDateTime> {
    use std::sync::LazyLock;
    static DAY_MONTH_YEAR: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(\d{1,2})(?:st|nd|rd|th)?\s+([\p{L}\p{M}]+)\.?,?\s+(\d{4})").unwrap()
    });
    static MONTH_DAY_YEAR: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"([\p{L}\p{M}]+)\.?\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})").unwrap()
    });
    static TIME: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)\b(\d{1,2}):(\d{2})(?::\d{2})?\s*([ap])?\.?m?\b").unwrap()
    });

    // Bengali digits become ASCII so one set of patterns covers both.
    let text: String = raw
        .chars()
        .map(|c| match c {
            '০'..='৯' => char::from(b'0' + (c as u32 - '০' as u32) as u8),
            _ => c,
        })
        .collect();
    let (day, month, year) = DAY_MONTH_YEAR
        .captures_iter(&text)
        .find_map(|c| Some((c[1].parse().ok()?, month_number(&c[2])?, c[3].parse().ok()?)))
        .or_else(|| {
            MONTH_DAY_YEAR
                .captures_iter(&text)
                .find_map(|c| Some((c[2].parse().ok()?, month_number(&c[1])?, c[3].parse().ok()?)))
        })?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    let (mut hour, minute) = TIME
        .captures(&text)
        .and_then(|c| {
            let h: u32 = c[1].parse().ok()?;
            let m: u32 = c[2].parse().ok()?;
            let h = match c.get(3).map(|x| x.as_str().to_ascii_lowercase()) {
                Some(ref p) if p == "p" && h < 12 => h + 12,
                Some(ref p) if p == "a" && h == 12 => 0,
                _ => h,
            };
            Some((h, m))
        })
        .unwrap_or((0, 0));
    if hour > 23 {
        hour = 0;
    }
    date.and_hms_opt(hour, minute.min(59), 0)
}

fn month_number(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    const ENGLISH: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    if lower.len() >= 3
        && let Some(ix) = ENGLISH.iter().position(|m| lower.starts_with(m))
    {
        return Some(ix as u32 + 1);
    }
    const BENGALI: [&str; 12] = [
        "জানুয়ারি",
        "ফেব্রুয়ারি",
        "মার্চ",
        "এপ্রিল",
        "মে",
        "জুন",
        "জুলাই",
        "আগস্ট",
        "সেপ্টেম্বর",
        "অক্টোবর",
        "নভেম্বর",
        "ডিসেম্বর",
    ];
    // Bengali spellings vary (জানুয়ারী, আগষ্ট), so compare the first two letters, but
    // "মে" (May) must match exactly.
    let prefix: String = lower.chars().take(2).collect();
    BENGALI
        .iter()
        .position(|m| {
            if *m == "মে" {
                lower == "মে"
            } else {
                m.chars().take(2).collect::<String>() == prefix
            }
        })
        .map(|ix| ix as u32 + 1)
}

/// Where the stored date came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateSource {
    Publisher,
    Feed,
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reconciled {
    /// RFC 3339 in UTC, e.g. `2026-09-05T12:42:00Z`.
    pub published_at: Option<String>,
    pub source: DateSource,
    /// The feed's date was off from the publisher's by more than half an hour.
    pub feed_was_wrong: bool,
}

const AGREE: TimeDelta = TimeDelta::minutes(30);

/// Time zones news sites commonly print local times in (UTC+6 Bangladesh, +5:30 India,
/// +5 Pakistan, +5:45 Nepal, +3 Gulf, 0, +1 and +2 Europe, -5 US East).
const LIKELY_OFFSETS_MIN: [i32; 9] = [360, 330, 300, 345, 180, 0, 60, 120, -300];

/// Picks the publisher's date when it is usable, the feed's otherwise.
///
/// - A publisher date in the future, or before 2000, is ignored.
/// - A publisher date later than the feed's by more than 30 minutes is usually its
///   "last updated" time, so the feed's earlier date is kept.
/// - A local time without a zone is read in the first common zone that puts it within 30
///   minutes of the feed's date; with no feed date it is read as UTC+6 (Bangladesh).
pub fn reconcile(feed: Option<&str>, publisher: Option<&str>, now: DateTime<Utc>) -> Reconciled {
    let feed_utc = feed.and_then(parse).map(|p| match p {
        Parsed::Zoned(d) => d.with_timezone(&Utc),
        Parsed::Local(n) => n.and_utc(),
    });
    let plausible =
        |d: &DateTime<Utc>| *d <= now + TimeDelta::minutes(10) && d.timestamp() > 946_684_800;
    let publisher_utc = publisher.and_then(parse).and_then(|p| match p {
        Parsed::Zoned(d) => Some(d.with_timezone(&Utc)),
        Parsed::Local(n) => {
            let at = |mins: i32| n.and_utc() - TimeDelta::minutes(mins.into());
            match feed_utc {
                // The first common zone (in the order above) that agrees with the feed.
                Some(f) => LIKELY_OFFSETS_MIN
                    .iter()
                    .map(|m| at(*m))
                    .find(|d| (*d - f).abs() <= AGREE),
                None => Some(at(360)),
            }
        }
    });
    let feed_utc = feed_utc.filter(plausible);
    let publisher_utc = publisher_utc.filter(plausible);
    let fmt = |d: DateTime<Utc>| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    match (publisher_utc, feed_utc) {
        (Some(p), Some(f)) if p - f > AGREE => Reconciled {
            published_at: Some(fmt(f)),
            source: DateSource::Feed,
            feed_was_wrong: false,
        },
        (Some(p), f) => Reconciled {
            published_at: Some(fmt(p)),
            source: DateSource::Publisher,
            feed_was_wrong: f.is_some_and(|f| (f - p).abs() > AGREE),
        },
        (None, Some(f)) => Reconciled {
            published_at: Some(fmt(f)),
            source: DateSource::Feed,
            feed_was_wrong: false,
        },
        (None, None) => Reconciled {
            published_at: None,
            source: DateSource::None,
            feed_was_wrong: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dates_written_out_by_sites() {
        let at = |s: &str| match parse(s) {
            Some(Parsed::Local(n)) => n.format("%Y-%m-%d %H:%M").to_string(),
            other => format!("{other:?}"),
        };
        assert_eq!(month_number("June"), Some(6));
        assert!(
            parse_written("12:43 pm, 8 June 2023, Thu").is_some(),
            "written"
        );
        assert_eq!(at("12:43 pm, 8 June 2023, Thu"), "2023-06-08 12:43");
        assert_eq!(at("1:08 pm, 31 October 2024, Thu"), "2024-10-31 13:08");
        assert_eq!(at("June 8, 2023 9:05 AM"), "2023-06-08 09:05");
        assert_eq!(at("৮ জুন ২০২৩, ১২:৪৩"), "2023-06-08 12:43");
        assert_eq!(at("৫ মে ২০২৪"), "2024-05-05 00:00");
        assert!(parse("yesterday").is_none());
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-14T10:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn publisher_corrects_a_late_feed_date() {
        let r = reconcile(
            Some("Sun, 06 Sep 2026 03:10:00 GMT"),
            Some("2026-09-05T18:42:00+06:00"),
            now(),
        );
        assert_eq!(r.published_at.as_deref(), Some("2026-09-05T12:42:00Z"));
        assert_eq!(r.source, DateSource::Publisher);
        assert!(r.feed_was_wrong);
    }

    #[test]
    fn later_publisher_date_is_an_update_time() {
        let r = reconcile(
            Some("Sat, 05 Sep 2026 12:42:00 GMT"),
            Some("2026-09-07T09:00:00+06:00"),
            now(),
        );
        assert_eq!(r.published_at.as_deref(), Some("2026-09-05T12:42:00Z"));
        assert_eq!(r.source, DateSource::Feed);
    }

    #[test]
    fn local_time_is_read_in_the_zone_matching_the_feed() {
        let r = reconcile(
            Some("Sat, 05 Sep 2026 12:50:00 GMT"),
            Some("2026-09-05 18:42:00"),
            now(),
        );
        assert_eq!(r.published_at.as_deref(), Some("2026-09-05T12:42:00Z"));
        let india = reconcile(
            Some("Sat, 05 Sep 2026 13:15:00 GMT"),
            Some("2026-09-05 18:42"),
            now(),
        );
        assert_eq!(india.published_at.as_deref(), Some("2026-09-05T13:12:00Z"));
    }

    #[test]
    fn future_or_missing_dates_fall_back() {
        let r = reconcile(
            Some("Sat, 05 Sep 2026 12:42:00 GMT"),
            Some("2027-01-01T00:00:00Z"),
            now(),
        );
        assert_eq!(r.source, DateSource::Feed);
        let none = reconcile(None, Some("not a date"), now());
        assert_eq!(none.published_at, None);
        let only_page = reconcile(None, Some("2026-09-05 18:42"), now());
        assert_eq!(
            only_page.published_at.as_deref(),
            Some("2026-09-05T12:42:00Z")
        );
    }
}
