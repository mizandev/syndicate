//! In-app background automation (replaces Echosphere's Task Scheduler / cron runs).
//!
//! Every minute the loop checks the settings. When `scheduler.enabled` is true it:
//! - every `scheduler.poll_interval_minutes`: ingests feeds, adds new outlets to live
//!   posts, and (if `scheduler.auto_draft`) generates drafts;
//! - publishes one *approved* draft at a time, only inside the posting window
//!   (`scheduler.posting_hours`, local time), at least `scheduler.min_minutes_between_posts`
//!   apart and at most `scheduler.max_posts_per_day` per day. Nothing is published
//!   without a person approving it first.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Timelike};

use crate::ai::AccountPool;
use crate::db::Database;

const TICK: Duration = Duration::from_secs(60);

/// Pacing rules for automatic publishing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostingPolicy {
    /// Local hours `[start, end)` during which posting is allowed; `start > end` wraps
    /// past midnight.
    pub window_start_hour: u32,
    pub window_end_hour: u32,
    pub min_gap_minutes: i64,
    pub max_posts_per_day: usize,
}

impl Default for PostingPolicy {
    fn default() -> Self {
        Self {
            window_start_hour: 8,
            window_end_hour: 23,
            min_gap_minutes: 30,
            max_posts_per_day: 12,
        }
    }
}

impl PostingPolicy {
    /// Parses `"08-23"` style windows; invalid input keeps the default.
    pub fn with_window(mut self, raw: &str) -> Self {
        if let Some((a, b)) = raw.trim().split_once('-')
            && let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>())
            && a < 24
            && b <= 24
            && a != b
        {
            self.window_start_hour = a;
            self.window_end_hour = b;
        }
        self
    }

    pub fn in_window(&self, hour: u32) -> bool {
        if self.window_start_hour < self.window_end_hour {
            (self.window_start_hour..self.window_end_hour).contains(&hour)
        } else {
            hour >= self.window_start_hour || hour < self.window_end_hour
        }
    }

    /// Whether one more post may go out now.
    pub fn may_post(
        &self,
        now: DateTime<Local>,
        last_post: Option<DateTime<Local>>,
        posted_today: usize,
    ) -> bool {
        if !self.in_window(now.hour()) || posted_today >= self.max_posts_per_day {
            return false;
        }
        match last_post {
            Some(last) => (now - last).num_minutes() >= self.min_gap_minutes,
            None => true,
        }
    }
}

/// Everything the background loop needs.
pub struct SchedulerDeps {
    pub db: Arc<Database>,
    pub data_dir: PathBuf,
    pub master_key: Arc<String>,
    pub ai_pool: Arc<AccountPool>,
    /// Held while ingestion/drafting runs so manual and scheduled runs never overlap.
    pub pipeline_lock: Arc<tokio::sync::Mutex<()>>,
}

/// Starts the background loop on `runtime`. It idles while automation is turned off.
pub fn spawn(runtime: &tokio::runtime::Runtime, deps: SchedulerDeps) {
    runtime.spawn(async move {
        let mut last_cycle: Option<DateTime<Local>> = None;
        loop {
            tokio::time::sleep(TICK).await;
            if let Err(error) = tick(&deps, &mut last_cycle).await {
                tracing::warn!(error = %error, "scheduler tick failed");
                let _ = deps.db.set_setting(
                    "scheduler.last_run_summary",
                    &format!("{}: error: {error:#}", Local::now().format("%d %b %H:%M")),
                    "string",
                );
            }
        }
    });
}

fn setting_bool(db: &Database, key: &str, default: bool) -> bool {
    db.get_setting(key)
        .ok()
        .flatten()
        .map(|v| matches!(v.trim(), "true" | "1" | "yes"))
        .unwrap_or(default)
}

fn setting_i64(db: &Database, key: &str, default: i64) -> i64 {
    db.get_setting(key)
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

/// Reads the posting policy from settings.
pub fn posting_policy(db: &Database) -> PostingPolicy {
    let defaults = PostingPolicy::default();
    PostingPolicy {
        min_gap_minutes: setting_i64(
            db,
            "scheduler.min_minutes_between_posts",
            defaults.min_gap_minutes,
        )
        .max(1),
        max_posts_per_day: setting_i64(
            db,
            "scheduler.max_posts_per_day",
            defaults.max_posts_per_day as i64,
        )
        .max(0) as usize,
        ..defaults
    }
    .with_window(
        &db.get_setting("scheduler.posting_hours")
            .ok()
            .flatten()
            .unwrap_or_default(),
    )
}

async fn tick(
    deps: &SchedulerDeps,
    last_cycle: &mut Option<DateTime<Local>>,
) -> anyhow::Result<()> {
    let db = &deps.db;
    if !setting_bool(db, "scheduler.enabled", false) {
        return Ok(());
    }
    let now = Local::now();
    let mut summary = Vec::new();

    let interval = setting_i64(db, "scheduler.poll_interval_minutes", 30).max(5);
    let due = last_cycle.is_none_or(|last| (now - last).num_minutes() >= interval);
    if due && let Ok(_guard) = deps.pipeline_lock.try_lock() {
        *last_cycle = Some(now);
        let translated = crate::ai::prepare_search_terms(
            db,
            &deps.ai_pool,
            Some(deps.master_key.as_str()),
            None,
        )
        .await?;
        if translated.translations > 0 {
            summary.push(format!("translated {} terms", translated.translations));
        }
        let ingest = crate::ingestion::run_ingestion_once(db, None).await?;
        summary.push(format!(
            "ingested {} new ({} merged)",
            ingest.articles_saved, ingest.stories_merged
        ));
        let live = crate::publisher::sync_live_posts(db, &deps.master_key).await?;
        if live.updated > 0 {
            summary.push(format!("updated {} live posts", live.updated));
        }
        if setting_bool(db, "scheduler.auto_draft", true) {
            let drafted =
                crate::ai::run_drafting_once(db, &deps.ai_pool, Some(deps.master_key.as_str()))
                    .await?;
            summary.push(format!("drafted {}", drafted.drafted));
            if let Some(error) = drafted.last_error {
                summary.push(format!("drafting stopped: {error}"));
            }
        }
    }

    let policy = posting_policy(db);
    let posted_today = posts_today(db, now)?;
    let last_post = db
        .last_successful_delivery_at()?
        .and_then(|raw| from_sqlite_utc(&raw));
    if policy.may_post(now, last_post, posted_today)
        && let Some(draft_id) = db.oldest_approved_draft_id()?
    {
        match crate::publisher::publish_draft(db, &deps.data_dir, &deps.master_key, draft_id).await
        {
            Ok(outcome) => summary.push(format!("published to {}", outcome.page_name)),
            Err(error) => summary.push(format!("publish failed: {error:#}")),
        }
    }

    if !summary.is_empty() {
        db.set_setting(
            "scheduler.last_run_summary",
            &format!("{}: {}", now.format("%d %b %H:%M"), summary.join(", ")),
            "string",
        )?;
    }
    Ok(())
}

/// SQLite `datetime('now')` strings are UTC `YYYY-MM-DD HH:MM:SS`.
/// Successful Facebook posts since local midnight.
pub fn posts_today(db: &Database, now: DateTime<Local>) -> anyhow::Result<usize> {
    let midnight = now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|t| Local.from_local_datetime(&t).single())
        .unwrap_or(now);
    db.successful_deliveries_since(&to_sqlite_utc(midnight))
}

fn to_sqlite_utc(t: DateTime<Local>) -> String {
    t.with_timezone(&chrono::Utc)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

fn from_sqlite_utc(raw: &str) -> Option<DateTime<Local>> {
    NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|n| chrono::Utc.from_utc_datetime(&n).with_timezone(&Local))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 14, hour, minute, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn posts_only_inside_the_window_with_gaps_and_a_daily_cap() {
        let policy = PostingPolicy::default().with_window("08-23");
        assert!(!policy.may_post(at(7, 59), None, 0));
        assert!(policy.may_post(at(8, 0), None, 0));
        assert!(!policy.may_post(at(23, 0), None, 0));
        assert!(
            !policy.may_post(at(12, 20), Some(at(12, 0)), 1),
            "30 min gap"
        );
        assert!(policy.may_post(at(12, 30), Some(at(12, 0)), 1));
        assert!(!policy.may_post(at(12, 30), None, 12), "daily cap");
    }

    #[test]
    fn overnight_windows_wrap_midnight() {
        let policy = PostingPolicy::default().with_window("20-02");
        assert!(policy.in_window(21));
        assert!(policy.in_window(1));
        assert!(!policy.in_window(12));
        assert_eq!(
            PostingPolicy::default().with_window("junk"),
            PostingPolicy::default()
        );
    }

    #[test]
    fn sqlite_timestamps_round_trip() {
        let t = at(9, 15);
        assert_eq!(from_sqlite_utc(&to_sqlite_utc(t)), Some(t));
    }

    #[test]
    fn delivery_queries_drive_pacing() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.oldest_approved_draft_id().unwrap(), None);
        assert_eq!(db.last_successful_delivery_at().unwrap(), None);
        assert_eq!(
            db.successful_deliveries_since("2000-01-01 00:00:00")
                .unwrap(),
            0
        );
        let policy = posting_policy(&db);
        assert_eq!(policy, PostingPolicy::default());
    }
}
