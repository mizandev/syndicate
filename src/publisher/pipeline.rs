//! Approved draft -> branded media -> Facebook Page post -> first-comment sources -> log.
//!
//! Mirrors Echosphere's publish stage (`publisher.py` + `branding.py`) for a local desktop:
//! the source image is cached on disk, the 3-grid card is rendered with the locally
//! installed Edge/Chrome, and the PNG is uploaded straight to the Page as multipart bytes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Client;

use crate::db::Database;
use crate::domain::{DraftStatus, FacebookPage, NicheDraft, PostMode, SourceRef};
use crate::media::{is_editorial_dimensions, parse_image_dimensions};
use crate::publisher::facebook::{
    compose_post_text, edit_message, error_means_removed, post_first_comment, post_text_only,
    post_with_image, post_with_link,
};
use crate::renderer::{CardRenderRequest, render_card_png};

/// Failed attempts before a draft is parked in `dead_letter`.
pub const MAX_PUBLISH_ATTEMPTS: i64 = 3;
const MAX_SOURCE_IMAGE_BYTES: usize = 10 * 1024 * 1024;
const MIN_SOURCE_IMAGE_BYTES: usize = 5 * 1024;
const MIN_SOURCE_IMAGE_PX: u32 = 200;

/// What was actually posted.
#[derive(Debug, Clone)]
pub struct PublishOutcome {
    pub fb_post_id: String,
    pub page_name: String,
    pub post_mode: PostMode,
    pub first_comment_id: Option<String>,
    /// Non-fatal problems, such as falling back from a branded card to a link post.
    pub warnings: Vec<String>,
}

/// Publishes one approved draft to its niche's Facebook Page.
pub async fn publish_draft(
    db: &Database,
    data_dir: &Path,
    master_key: &str,
    draft_id: i64,
) -> Result<PublishOutcome> {
    let draft = db.get_draft(draft_id)?.context("draft no longer exists")?;
    if draft.status != DraftStatus::Approved {
        bail!(
            "only approved drafts can be published (this one is {})",
            draft.status.as_str()
        );
    }
    let niche = db
        .list_niches()?
        .into_iter()
        .find(|n| n.id == draft.niche_id)
        .context("the draft's niche was deleted")?;
    let page = choose_page(db, &draft)?;
    let (_, envelope) = db
        .facebook_page_with_token(&page.id)?
        .context("Facebook Page was removed")?;
    let token = crate::crypto::decrypt_envelope(&envelope, master_key)
        .context("could not decrypt the Page token (was the vault key changed?)")?;

    let caption = compose_post_text(
        &draft.headline,
        &draft.body,
        draft.social_hook.as_deref(),
        draft.engagement_question.as_deref(),
        &niche.source_attribution_label,
        &draft.source_name,
        &draft.source_url,
        niche.first_comment_sources,
        &niche.default_hashtags,
        &draft.hashtags,
        niche.max_hashtags,
    );

    if !db.claim_draft_for_publishing(draft_id)? {
        bail!("draft is already being published");
    }

    let attempt = deliver(db, data_dir, &draft, &page, &token, &caption, &niche).await;
    match attempt {
        Ok(outcome) => Ok(outcome),
        Err((mode, error)) => {
            let message = format!("{error:#}");
            let status = db.record_publish_failure(
                draft_id,
                Some(&page.id),
                mode,
                &caption,
                &message,
                MAX_PUBLISH_ATTEMPTS,
            )?;
            if status == DraftStatus::DeadLetter {
                bail!("{message} (gave up after {MAX_PUBLISH_ATTEMPTS} attempts)");
            }
            bail!("{message} (draft kept approved for a retry)");
        }
    }
}

async fn deliver(
    db: &Database,
    data_dir: &Path,
    draft: &NicheDraft,
    page: &FacebookPage,
    token: &str,
    caption: &str,
    niche: &crate::domain::Niche,
) -> std::result::Result<PublishOutcome, (PostMode, anyhow::Error)> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| (draft.post_mode, e.into()))?;
    let branding = db
        .niche_branding(&niche.id)
        .map_err(|e| (draft.post_mode, e))?;
    let browser = db.get_setting("browser.headless_path").ok().flatten();
    let graph = page.graph_api_version.as_str();
    let mut warnings = Vec::new();

    // Resolve the media for the requested mode, stepping down when something is missing.
    let wants_image = matches!(
        draft.post_mode,
        PostMode::BrandedCard | PostMode::SourcePhoto | PostMode::Gallery
    );
    let source_image = if wants_image {
        match db
            .article_lead_image(draft.canonical_item_id)
            .ok()
            .flatten()
        {
            Some(url) => match cache_source_image(&client, data_dir, &url).await {
                Ok(path) => Some(path),
                Err(error) => {
                    warnings.push(format!("source image skipped: {error:#}"));
                    None
                }
            },
            None => None,
        }
    } else {
        None
    };

    let mut mode = draft.post_mode;
    let mut card_path: Option<PathBuf> = None;
    if mode == PostMode::BrandedCard {
        let output = data_dir
            .join("media")
            .join("cards")
            .join(format!("draft-{}.png", draft.id));
        let date_label = chrono::Local::now().format("%d %b %Y").to_string();
        let source_label = format!("{} {}", niche.source_attribution_label, draft.source_name);
        let request = CardRenderRequest {
            headline: &draft.headline,
            date_label: &date_label,
            source_label: &source_label,
            background_path: source_image.as_deref(),
            branding: &branding,
            custom_font: crate::fonts::card_font(branding.font_path.as_deref(), data_dir),
        };
        match render_card_png(&request, &output, browser.as_deref()).await {
            Ok(path) => card_path = Some(path),
            Err(error) => {
                warnings.push(format!("branded card not rendered: {error:#}"));
                mode = PostMode::SourcePhoto;
            }
        }
    }
    if matches!(mode, PostMode::SourcePhoto | PostMode::Gallery) && source_image.is_none() {
        mode = PostMode::LinkCard;
    }
    if mode == PostMode::LinkCard && draft.source_url.trim().is_empty() {
        mode = PostMode::TextOnly;
    }
    if mode != draft.post_mode {
        warnings.push(format!(
            "posted as {} instead of {}",
            mode.as_str(),
            draft.post_mode.as_str()
        ));
    }

    let posted = match mode {
        PostMode::BrandedCard => {
            let path = card_path
                .as_deref()
                .expect("card rendered for branded mode");
            post_with_image(&client, graph, &page.page_id, token, caption, path).await
        }
        PostMode::SourcePhoto | PostMode::Gallery => {
            let path = source_image.as_deref().expect("source image present");
            post_with_image(&client, graph, &page.page_id, token, caption, path).await
        }
        PostMode::LinkCard => {
            post_with_link(
                &client,
                graph,
                &page.page_id,
                token,
                caption,
                &draft.source_url,
            )
            .await
        }
        PostMode::TextOnly => post_text_only(&client, graph, &page.page_id, token, caption).await,
    };
    let fb_post_id = posted.map_err(|e| (mode, e))?;
    if fb_post_id.is_empty() {
        return Err((
            mode,
            anyhow::anyhow!("Facebook accepted the post but returned no id"),
        ));
    }

    // Sources go in the first comment so the caption stays clean (Echosphere's default).
    let mut first_comment_id = None;
    if niche.first_comment_sources
        && let Some(comment) = sources_comment(
            &niche.source_attribution_label,
            &SourceRef {
                name: draft.source_name.clone(),
                url: draft.source_url.clone(),
            },
            &draft.other_sources,
        )
    {
        match post_first_comment(&client, graph, &fb_post_id, token, &comment).await {
            Ok(id) => first_comment_id = Some(id),
            // The post is live; a missing comment must not trigger a duplicate repost.
            Err(error) => warnings.push(format!("source comment failed: {error:#}")),
        }
    }

    let card_str = card_path.as_ref().map(|p| p.to_string_lossy().to_string());
    // Inline captions name only the primary outlet; a source comment names them all.
    // A failed comment is not retried by live sync, so count it as complete.
    let sources_sent = if niche.first_comment_sources {
        1 + draft.other_sources.len()
    } else {
        1
    };
    db.record_publish_success(
        draft.id,
        &page.id,
        &fb_post_id,
        mode,
        caption,
        first_comment_id.as_deref(),
        card_str.as_deref(),
        sources_sent,
    )
    .map_err(|e| (mode, e))?;

    Ok(PublishOutcome {
        fb_post_id,
        page_name: page.page_name.clone(),
        post_mode: mode,
        first_comment_id,
        warnings,
    })
}

/// Marker that separates later-added outlets from the original caption.
const ALSO_REPORTED_MARKER: &str = "\n\nAlso reported by:\n";

/// Result of one live-post source sync pass.
#[derive(Debug, Clone, Default)]
pub struct LiveSyncReport {
    pub checked: usize,
    pub updated: usize,
    pub removed: usize,
    pub failed: usize,
}

/// Echosphere's `update_live_post_on_duplicate`: when another outlet reports a story
/// that is already live on Facebook, add it to the post. Edits the source comment when
/// there is one, otherwise appends an "Also reported by" block to the caption.
pub async fn sync_live_posts(db: &Database, master_key: &str) -> Result<LiveSyncReport> {
    let mut report = LiveSyncReport::default();
    let enabled = db
        .get_setting("facebook.update_live_post_on_duplicate")?
        .map(|v| v.trim() != "false")
        .unwrap_or(true);
    if !enabled {
        return Ok(report);
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;
    let niches = db.list_niches()?;

    for item in db.live_posts_needing_source_sync()? {
        report.checked += 1;
        let Some(draft) = db.get_draft(item.draft_id)? else {
            continue;
        };
        let Some(niche) = niches.iter().find(|n| n.id == draft.niche_id) else {
            continue;
        };
        let Some((page, envelope)) = db.facebook_page_with_token(&item.page_row_id)? else {
            continue;
        };
        let Ok(token) = crate::crypto::decrypt_envelope(&envelope, master_key) else {
            report.failed += 1;
            continue;
        };
        let primary = SourceRef {
            name: draft.source_name.clone(),
            url: draft.source_url.clone(),
        };
        let previously = item
            .sources_sent
            .saturating_sub(1)
            .min(draft.other_sources.len());

        let (node_id, previous_text, new_text, edited_caption) = match &item.first_comment_id {
            Some(comment_id) => {
                let label = &niche.source_attribution_label;
                let before = sources_comment(label, &primary, &draft.other_sources[..previously])
                    .unwrap_or_default();
                let Some(after) = sources_comment(label, &primary, &draft.other_sources) else {
                    continue;
                };
                (comment_id.clone(), before, after, false)
            }
            None => {
                let base = item
                    .caption_sent
                    .split(ALSO_REPORTED_MARKER)
                    .next()
                    .unwrap_or_default()
                    .to_string();
                let lines: Vec<String> = draft
                    .other_sources
                    .iter()
                    .map(|s| format!("{} — {}", display_outlet(&s.name), s.url))
                    .collect();
                let after = format!("{base}{ALSO_REPORTED_MARKER}{}", lines.join("\n"));
                (
                    item.fb_post_id.clone(),
                    item.caption_sent.clone(),
                    after,
                    true,
                )
            }
        };

        match edit_message(
            &client,
            &page.graph_api_version,
            &node_id,
            &token,
            &new_text,
        )
        .await
        {
            Ok(()) => {
                db.record_source_sync(
                    item.delivery_log_id,
                    item.sources_now,
                    &previous_text,
                    &new_text,
                    edited_caption,
                )?;
                report.updated += 1;
            }
            Err(error) => {
                let message = format!("{error:#}");
                if error_means_removed(&message) {
                    db.mark_live_post_gone(
                        item.delivery_log_id,
                        item.draft_id,
                        "The Facebook post was removed, so new sources can't be added to it.",
                    )?;
                    report.removed += 1;
                } else {
                    // Permission or transient problems: try again after the next ingestion.
                    tracing::warn!(error = message, "live source sync failed");
                    report.failed += 1;
                }
            }
        }
    }
    Ok(report)
}

/// Renders a Brand Studio preview for `branding` using the niche's newest draft (headline
/// and source photo) or a sample headline. Older previews for the niche are removed.
pub async fn render_brand_preview(
    db: &Database,
    data_dir: &Path,
    branding: &crate::domain::NicheBranding,
) -> Result<PathBuf> {
    let latest = db
        .list_drafts(None, 200)?
        .into_iter()
        .find(|d| d.niche_id == branding.niche_id);
    let niche = db
        .list_niches()?
        .into_iter()
        .find(|n| n.id == branding.niche_id);
    let headline = latest
        .as_ref()
        .map(|d| d.headline.clone())
        .unwrap_or_else(
            || match niche.as_ref().map(|n| n.target_language.as_str()) {
                Some("bn") => "আপনার পোস্টের শিরোনাম এখানে এভাবে দেখাবে".to_string(),
                _ => "Your post headline will appear here like this".to_string(),
            },
        );
    let source = latest
        .as_ref()
        .map(|d| d.source_name.clone())
        .unwrap_or_else(|| "Example News".to_string());
    let label = niche
        .as_ref()
        .map(|n| n.source_attribution_label.clone())
        .unwrap_or_else(|| "Source:".to_string());

    let source_label = format!("{label} {source}");
    render_preview(
        db,
        data_dir,
        branding,
        &headline,
        &source_label,
        latest.as_ref().map(|d| d.canonical_item_id),
        &format!("brand-{}-", branding.niche_id),
    )
    .await
}

/// Renders the card a draft would be posted with, using `headline` (which may contain
/// unsaved edits) and the niche's current branding.
pub async fn render_draft_preview(
    db: &Database,
    data_dir: &Path,
    draft_id: i64,
    headline: &str,
) -> Result<PathBuf> {
    let draft = db
        .get_draft(draft_id)?
        .with_context(|| format!("draft {draft_id} not found"))?;
    let branding = db.niche_branding(&draft.niche_id)?;
    let label = db
        .list_niches()?
        .into_iter()
        .find(|n| n.id == draft.niche_id)
        .map(|n| n.source_attribution_label)
        .unwrap_or_else(|| "Source:".to_string());
    let source_label = format!("{label} {}", draft.source_name);
    render_preview(
        db,
        data_dir,
        &branding,
        headline,
        &source_label,
        Some(draft.canonical_item_id),
        &format!("draft-{draft_id}-"),
    )
    .await
}

async fn render_preview(
    db: &Database,
    data_dir: &Path,
    branding: &crate::domain::NicheBranding,
    headline: &str,
    source_label: &str,
    canonical_item_id: Option<i64>,
    prefix: &str,
) -> Result<PathBuf> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;
    let mut background = None;
    if let Some(item_id) = canonical_item_id
        && let Some(url) = db.article_lead_image(item_id)?
    {
        background = cache_source_image(&client, data_dir, &url).await.ok();
    }

    let dir = data_dir.join("media").join("previews");
    std::fs::create_dir_all(&dir)?;
    for entry in std::fs::read_dir(&dir)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    // A fresh file name per render so the UI image cache never shows a stale preview.
    let output = dir.join(format!(
        "{prefix}{}.png",
        chrono::Utc::now().timestamp_millis()
    ));
    let date_label = chrono::Local::now().format("%d %b %Y").to_string();
    let browser = db.get_setting("browser.headless_path")?;
    render_card_png(
        &CardRenderRequest {
            headline,
            date_label: &date_label,
            source_label,
            background_path: background.as_deref(),
            branding,
            custom_font: crate::fonts::card_font(branding.font_path.as_deref(), data_dir),
        },
        &output,
        browser.as_deref(),
    )
    .await
}

/// Picks the Page for a draft: its own assignment, else the niche's Page, else the only
/// connected Page.
fn choose_page(db: &Database, draft: &NicheDraft) -> Result<FacebookPage> {
    let pages: Vec<FacebookPage> = db
        .list_facebook_pages()?
        .into_iter()
        .filter(|p| p.is_active)
        .collect();
    if let Some(id) = draft.facebook_page_id.as_deref()
        && let Some(page) = pages.iter().find(|p| p.id == id)
    {
        return Ok(page.clone());
    }
    if let Some(page) = pages
        .iter()
        .find(|p| p.niche_id.as_deref() == Some(draft.niche_id.as_str()))
    {
        return Ok(page.clone());
    }
    match pages.as_slice() {
        [only] => Ok(only.clone()),
        [] => bail!("connect a Facebook Page on the Facebook screen first"),
        _ => bail!("several Pages are connected but none is assigned to this niche"),
    }
}

/// Builds the first-comment source block: label, then one "Outlet\nURL" block per source
/// (Echosphere's `format_source_block`), skipping repeated URLs.
pub fn sources_comment(label: &str, primary: &SourceRef, others: &[SourceRef]) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    let blocks: Vec<String> = std::iter::once(primary)
        .chain(others)
        .filter(|s| !s.url.trim().is_empty() && seen.insert(s.url.trim().to_string()))
        .map(|s| format!("{}\n{}", display_outlet(&s.name), s.url.trim()))
        .collect();
    if blocks.is_empty() {
        return None;
    }
    Some(format!("{}\n\n{}", label.trim(), blocks.join("\n\n")))
}

/// "prothomalo.com" -> "prothomalo"; outlet display names are kept as they are.
fn display_outlet(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return "Source".to_string();
    }
    for ext in [
        ".com.bd", ".co.uk", ".com", ".net", ".org", ".news", ".bd", ".io",
    ] {
        if let Some(stripped) = name.strip_suffix(ext)
            && !stripped.contains(' ')
        {
            return stripped.to_string();
        }
    }
    name.to_string()
}

/// Downloads and validates an article image into `media/sources`, reusing a cached copy.
pub(crate) async fn cache_source_image(
    client: &Client,
    data_dir: &Path,
    url: &str,
) -> Result<PathBuf> {
    let parsed = url::Url::parse(url).context("invalid image URL")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("unsupported image URL scheme");
    }
    let dir = data_dir.join("media").join("sources");
    let stem = crate::crypto::sha256_hex(url);
    for ext in ["jpg", "png", "webp", "gif"] {
        let cached = dir.join(format!("{stem}.{ext}"));
        if cached.exists() {
            return Ok(cached);
        }
    }

    let resp = client
        .get(parsed)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .context("image download failed")?;
    if !resp.status().is_success() {
        bail!("image download returned HTTP {}", resp.status());
    }
    let bytes = resp.bytes().await.context("image download failed")?;
    if bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        bail!("image is larger than 10 MB");
    }
    if bytes.len() < MIN_SOURCE_IMAGE_BYTES {
        bail!("image is too small to be an editorial photo");
    }
    let dims = parse_image_dimensions(&bytes).context("not a PNG, JPEG, GIF or WebP image")?;
    if !is_editorial_dimensions(dims, MIN_SOURCE_IMAGE_PX, MIN_SOURCE_IMAGE_PX) {
        bail!("image is only {}x{} px", dims.width, dims.height);
    }
    let ext = match dims.format {
        crate::media::ImageFormat::Png => "png",
        crate::media::ImageFormat::Gif => "gif",
        crate::media::ImageFormat::Webp => "webp",
        _ => "jpg",
    };
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{stem}.{ext}"));
    tokio::fs::write(&path, &bytes).await?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::NewDraft;
    use crate::test_support::fake_json_server;

    #[test]
    fn source_comment_lists_unique_outlets() {
        let primary = SourceRef {
            name: "prothomalo.com".into(),
            url: "https://prothomalo.com/a".into(),
        };
        let others = vec![
            SourceRef {
                name: "The Daily Star".into(),
                url: "https://thedailystar.net/b".into(),
            },
            primary.clone(),
        ];
        let comment = sources_comment("Sources:", &primary, &others).unwrap();
        assert_eq!(
            comment,
            "Sources:\n\nprothomalo\nhttps://prothomalo.com/a\n\nThe Daily Star\nhttps://thedailystar.net/b"
        );
        let empty = SourceRef {
            name: "X".into(),
            url: " ".into(),
        };
        assert!(sources_comment("Sources:", &empty, &[]).is_none());
    }

    fn seed_approved_draft(db: &Database) -> i64 {
        let niche_id = db.list_niches().unwrap()[0].id.clone();
        db.save_canonical_item(
            "https://news.example/story",
            "h-story",
            "news.example",
            "T",
            "T",
            Some("Body"),
            None,
            None,
            None,
            "enriched",
        )
        .unwrap();
        db.link_item_to_niche("h-story", &niche_id, "google_news")
            .unwrap();
        let item = db.list_draft_candidates(&niche_id, 1).unwrap().remove(0);
        let id = db
            .insert_draft(&NewDraft {
                canonical_item_id: item.canonical_item_id,
                niche_id,
                headline: "Headline".into(),
                body: "Body".into(),
                social_hook: None,
                engagement_question: None,
                hashtags: vec!["Jobs".into()],
            })
            .unwrap()
            .unwrap();
        db.update_draft_status(id, DraftStatus::Approved, None)
            .unwrap();
        id
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn publishes_link_post_with_source_comment() {
        let db = Database::open_in_memory().unwrap();
        let (base, requests) =
            fake_json_server(200, r#"{"id":"111_222","post_id":"111_222"}"#).await;
        let draft_id = seed_approved_draft(&db);
        let envelope = crate::crypto::encrypt_envelope("PAGE_TOKEN", "mk").unwrap();
        db.save_facebook_page("111", "Jobs Page", &envelope, None, &base)
            .unwrap();
        // Link posts need no browser or image, so this runs anywhere.
        db.conn_for_tests()
            .execute("UPDATE niche_branding SET post_mode='link_card'", [])
            .unwrap();
        db.conn_for_tests()
            .execute("UPDATE niche_drafts SET post_mode='link_card'", [])
            .unwrap();

        let dir = std::env::temp_dir().join(format!("syndicate-pub-{}", uuid::Uuid::new_v4()));
        let outcome = publish_draft(&db, &dir, "mk", draft_id).await.unwrap();
        assert_eq!(outcome.fb_post_id, "111_222");
        assert_eq!(outcome.post_mode, PostMode::LinkCard);
        assert!(outcome.first_comment_id.is_some());
        assert_eq!(
            db.get_draft(draft_id).unwrap().unwrap().status,
            DraftStatus::Published
        );

        let seen = requests.lock().unwrap().clone();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(seen[0].starts_with("POST /111/feed"));
        assert!(seen[0].contains("access_token=PAGE_TOKEN"));
        assert!(seen[1].starts_with("POST /111_222/comments"));

        // Publishing again is refused: the draft is no longer approved.
        assert!(publish_draft(&db, &dir, "mk", draft_id).await.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn new_duplicate_sources_are_added_to_the_live_comment() {
        let db = Database::open_in_memory().unwrap();
        let (base, requests) = fake_json_server(200, r#"{"id":"111_222","success":true}"#).await;
        let draft_id = seed_approved_draft(&db);
        let envelope = crate::crypto::encrypt_envelope("PAGE_TOKEN", "mk").unwrap();
        db.save_facebook_page("111", "Jobs Page", &envelope, None, &base)
            .unwrap();
        db.conn_for_tests()
            .execute("UPDATE niche_drafts SET post_mode='text_only'", [])
            .unwrap();
        let dir = std::env::temp_dir();
        publish_draft(&db, &dir, "mk", draft_id).await.unwrap();
        assert_eq!(sync_live_posts(&db, "mk").await.unwrap().checked, 0);

        // Another outlet reports the same story after it went live.
        let parent = db.get_draft(draft_id).unwrap().unwrap().canonical_item_id;
        db.save_canonical_item(
            "https://other.example/x",
            "h-other",
            "The Daily Star",
            "T",
            "T",
            Some("B"),
            None,
            None,
            None,
            "enriched",
        )
        .unwrap();
        db.attach_duplicate("h-other", parent, 90.0).unwrap();
        requests.lock().unwrap().clear();

        let report = sync_live_posts(&db, "mk").await.unwrap();
        assert_eq!((report.checked, report.updated), (1, 1), "{report:?}");
        let seen = requests.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].starts_with("POST /111_222 "), "{}", seen[0]);
        assert!(seen[0].contains("The+Daily+Star"), "{}", seen[0]);
        // Already in sync: nothing more to do.
        assert_eq!(sync_live_posts(&db, "mk").await.unwrap().checked, 0);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn removed_posts_stop_live_sync() {
        let db = Database::open_in_memory().unwrap();
        let draft_id = seed_approved_draft(&db);
        let (ok_base, _) = fake_json_server(200, r#"{"id":"111_222"}"#).await;
        let envelope = crate::crypto::encrypt_envelope("PAGE_TOKEN", "mk").unwrap();
        db.save_facebook_page("111", "Jobs Page", &envelope, None, &ok_base)
            .unwrap();
        db.conn_for_tests()
            .execute("UPDATE niche_drafts SET post_mode='text_only'", [])
            .unwrap();
        publish_draft(&db, &std::env::temp_dir(), "mk", draft_id)
            .await
            .unwrap();
        let parent = db.get_draft(draft_id).unwrap().unwrap().canonical_item_id;
        db.save_canonical_item(
            "https://other.example/x",
            "h-other",
            "Other",
            "T",
            "T",
            Some("B"),
            None,
            None,
            None,
            "enriched",
        )
        .unwrap();
        db.attach_duplicate("h-other", parent, 90.0).unwrap();

        let (gone_base, _) = fake_json_server(
            400,
            r#"{"error":{"message":"Object with ID '111_222' does not exist","code":100}}"#,
        )
        .await;
        db.conn_for_tests()
            .execute(
                "UPDATE facebook_pages SET graph_api_version=?1",
                [&gone_base],
            )
            .unwrap();
        let report = sync_live_posts(&db, "mk").await.unwrap();
        assert_eq!(report.removed, 1, "{report:?}");
        assert!(db.live_posts_needing_source_sync().unwrap().is_empty());
        assert!(
            db.get_draft(draft_id)
                .unwrap()
                .unwrap()
                .last_error
                .is_some()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failures_retry_then_dead_letter() {
        let db = Database::open_in_memory().unwrap();
        let (base, _) =
            fake_json_server(400, r#"{"error":{"message":"Invalid token","code":190}}"#).await;
        let draft_id = seed_approved_draft(&db);
        let envelope = crate::crypto::encrypt_envelope("BAD", "mk").unwrap();
        db.save_facebook_page("111", "Jobs Page", &envelope, None, &base)
            .unwrap();
        db.conn_for_tests()
            .execute("UPDATE niche_drafts SET post_mode='text_only'", [])
            .unwrap();
        let dir = std::env::temp_dir();
        for attempt in 1..=MAX_PUBLISH_ATTEMPTS {
            let error = publish_draft(&db, &dir, "mk", draft_id).await.unwrap_err();
            let draft = db.get_draft(draft_id).unwrap().unwrap();
            if attempt < MAX_PUBLISH_ATTEMPTS {
                assert_eq!(draft.status, DraftStatus::Approved, "{error}");
            } else {
                assert_eq!(draft.status, DraftStatus::DeadLetter, "{error}");
                assert!(draft.last_error.unwrap().contains("Invalid token"));
            }
        }
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;

    /// Renders a real card with the locally installed Edge/Chrome; skipped when none exists.
    #[tokio::test]
    async fn renders_branded_card_png_with_local_browser() {
        if crate::fetcher::find_local_chromium(None).is_none() {
            return;
        }
        let db = Database::open_in_memory().unwrap();
        let branding = db.niche_branding("niche-tech-ai").unwrap();
        let dir = std::env::temp_dir().join(format!("syndicate-card-{}", uuid::Uuid::new_v4()));
        // One headline per bundled script; samples are kept in %TEMP% for eyeballing.
        let headlines = [
            ("bn", "৫ হাজার শিক্ষক নিয়োগের বিজ্ঞপ্তি প্রকাশ"),
            (
                "bnmix",
                "ঢাকায় Google ও Microsoft-এর নতুন অফিস, ২০২৭ সালে ৫০০ নিয়োগ",
            ),
            ("hi", "सरकारी नौकरियों में 5,000 नई भर्तियों की घोषणा"),
            ("ar", "الإعلان عن 5000 وظيفة جديدة للمعلمين"),
            ("ta", "5,000 ஆசிரியர் பணியிடங்கள் அறிவிப்பு"),
            ("en", "Government announces 5,000 new teacher posts"),
        ];
        for (code, headline) in headlines {
            let request = CardRenderRequest {
                headline,
                date_label: "14 Dec 2026",
                source_label: "Sources: Prothom Alo",
                background_path: None,
                branding: &branding,
                custom_font: None,
            };
            let out = dir.join(format!("card-{code}.png"));
            let path = render_card_png(&request, &out, None).await.unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let dims = parse_image_dimensions(&bytes).unwrap();
            assert_eq!((dims.width, dims.height), (1080, 1080));
            let _ = std::fs::copy(
                &path,
                std::env::temp_dir().join(format!("syndicate-card-sample-{code}.png")),
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Brand Studio's preview path end to end: no drafts yet, so a sample headline is used.
    #[tokio::test]
    async fn renders_brand_preview_without_drafts() {
        if crate::fetcher::find_local_chromium(None).is_none() {
            return;
        }
        let db = Database::open_in_memory().unwrap();
        let branding = db.niche_branding("niche-tech-ai").unwrap();
        let dir = std::env::temp_dir().join(format!("syndicate-preview-{}", uuid::Uuid::new_v4()));
        let first = render_brand_preview(&db, &dir, &branding).await.unwrap();
        let second = render_brand_preview(&db, &dir, &branding).await.unwrap();
        assert!(second.exists());
        assert!(
            !first.exists() || first == second,
            "older preview is cleaned up"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Downloads a Google Font and renders a Bengali card with it. Needs the internet.
    #[tokio::test]
    #[ignore = "downloads from Google Fonts"]
    async fn renders_card_with_downloaded_google_font() {
        if crate::fetcher::find_local_chromium(None).is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("syndicate-gfont-{}", uuid::Uuid::new_v4()));
        let files = crate::fonts::download_google_font("Hind Siliguri", &dir)
            .await
            .unwrap();
        assert_eq!(files.len(), 2, "regular and bold");
        let db = Database::open_in_memory().unwrap();
        let branding = db.niche_branding("niche-tech-ai").unwrap();
        let request = CardRenderRequest {
            headline: "ঢাকায় Google ও Microsoft-এর নতুন অফিস, ২০২৭ সালে ৫০০ নিয়োগ",
            date_label: "14 Dec 2026",
            source_label: "Sources: Prothom Alo",
            background_path: None,
            branding: &branding,
            custom_font: crate::fonts::card_font(Some("google:Hind Siliguri"), &dir),
        };
        let path = render_card_png(&request, &dir.join("card.png"), None)
            .await
            .unwrap();
        let _ = std::fs::copy(
            &path,
            std::env::temp_dir().join("syndicate-card-sample-gfont.png"),
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
