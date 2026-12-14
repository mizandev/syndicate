//! Main GPUI Kit desktop window shell for Syndicate.
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable, Theme, ThemeMode,
    button::Button,
    input::{InputEvent, InputState},
    sidebar::{
        Sidebar, SidebarCollapsible, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu,
        SidebarMenuItem, SidebarToggleButton,
    },
    *,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppSnapshot, Route, SyndicateCore};
use crate::domain::{DraftStatus, LlmProvider};
use crate::ui::views;

pub struct SyndicateShell {
    core: SyndicateCore,
    snapshot: AppSnapshot,
    route: Route,
    sidebar_collapsed: bool,
    selected_draft_id: Option<i64>,
    selected_article_id: Option<i64>,
    key_name_input: Entity<InputState>,
    key_value_input: Entity<InputState>,
    key_account_input: Entity<InputState>,
    new_key_provider: LlmProvider,
    status_note: Option<SharedString>,
    ingestion_running: bool,
    drafting_running: bool,
    publishing_draft: Option<i64>,
    page_token_input: Entity<InputState>,
    page_task_running: bool,
    brand_studio: Entity<crate::ui::brand::BrandStudio>,
    niche_editor: Entity<crate::ui::niches::NicheEditor>,
    settings_panel: Entity<crate::ui::settings::SettingsPanel>,
    key_setup: Entity<crate::ui::key_setup::KeySetup>,
    facebook_setup: Entity<crate::ui::facebook_setup::FacebookSetup>,
    draft_editor: Entity<crate::ui::draft_editor::DraftEditor>,
    article_query: Entity<InputState>,
    article_page: usize,
    /// Article photo URL -> its copy on this PC.
    article_images: std::collections::HashMap<String, crate::media::cache::CachedImage>,
    /// Photo URLs that could not be fetched this session (not retried).
    failed_images: std::collections::HashSet<String>,
    images_loading: bool,
    rereading_article: Option<i64>,
    /// Articles already read again this session, so a short one-paragraph story is not
    /// fetched on every open.
    reread_done: std::collections::HashSet<i64>,
    _subscriptions: Vec<Subscription>,
}

impl SyndicateShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = SyndicateCore::initialize().expect("failed to initialize Syndicate local core");
        let bengali_font = core
            .db
            .get_setting(crate::fonts::UI_BENGALI_FONT_SETTING)
            .ok()
            .flatten();
        crate::ui::fonts::init(&core.data_dir, bengali_font.as_deref(), cx);
        let snapshot = core.snapshot();
        let selected_draft_id = snapshot.drafts.first().map(|d| d.id);

        let article_query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search titles and outlets"));

        let key_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Label, e.g. groq-personal-1"));
        let key_value_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Paste API key (stored encrypted)")
        });
        let key_account_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Cloudflare account ID (optional, looked up for you)")
        });

        let page_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Paste a Facebook Page or user access token (stored encrypted)")
        });

        let sub = cx.subscribe_in(&article_query, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.article_page = 0;
                cx.notify();
            }
        });

        let brand_studio = {
            let db = core.db.clone();
            let data_dir = core.data_dir.clone();
            let runtime = core.runtime.handle().clone();
            cx.new(|cx| crate::ui::brand::BrandStudio::new(db, data_dir, runtime, window, cx))
        };
        let niche_editor = {
            let db = core.db.clone();
            let ai = crate::ui::niches::TermAi {
                pool: core.ai_pool.clone(),
                master_key: core.master_key.clone(),
                runtime: core.runtime.handle().clone(),
            };
            cx.new(|cx| crate::ui::niches::NicheEditor::new(db, ai, window, cx))
        };
        let settings_panel = {
            let db = core.db.clone();
            let data_dir = core.data_dir.clone();
            let runtime = core.runtime.handle().clone();
            cx.new(|cx| crate::ui::settings::SettingsPanel::new(db, data_dir, runtime, window, cx))
        };
        let draft_editor = {
            let db = core.db.clone();
            let data_dir = core.data_dir.clone();
            let runtime = core.runtime.handle().clone();
            cx.new(|cx| {
                crate::ui::draft_editor::DraftEditor::new(db, data_dir, runtime, window, cx)
            })
        };
        {
            let first = snapshot.drafts.first().cloned();
            draft_editor.update(cx, |editor, cx| editor.set_draft(first, None, cx));
        }
        let draft_sub = cx.subscribe(&draft_editor, |this, _, event, cx| {
            use crate::ui::draft_editor::DraftEvent;
            match event {
                DraftEvent::Approve(id) => this.set_draft_status(
                    *id,
                    DraftStatus::Approved,
                    None,
                    "Approved. It will be posted in the next posting slot, or click Publish Now.",
                    cx,
                ),
                DraftEvent::Reject(id) => this.set_draft_status(
                    *id,
                    DraftStatus::Rejected,
                    Some("Rejected in Review Gate"),
                    "Rejected.",
                    cx,
                ),
                DraftEvent::Publish(id) => this.start_publish(*id, cx),
                DraftEvent::Saved => this.refresh_snapshot(cx),
            }
        });
        let key_setup = {
            let (db, master_key, runtime) = (
                core.db.clone(),
                core.master_key.clone(),
                core.runtime.handle().clone(),
            );
            cx.new(|_| crate::ui::key_setup::KeySetup::new(db, master_key, runtime))
        };
        let facebook_setup = {
            let (db, master_key, runtime) = (
                core.db.clone(),
                core.master_key.clone(),
                core.runtime.handle().clone(),
            );
            cx.new(|_| crate::ui::facebook_setup::FacebookSetup::new(db, master_key, runtime))
        };
        let fb_sub = cx.subscribe(
            &facebook_setup,
            |this, _, _: &crate::ui::facebook_setup::FacebookChanged, cx| this.refresh_snapshot(cx),
        );
        let key_sub = cx.subscribe(
            &key_setup,
            |this, _, _: &crate::ui::key_setup::KeySaved, cx| this.refresh_snapshot(cx),
        );
        let settings_sub = cx.subscribe(
            &settings_panel,
            |this, _, _: &crate::ui::settings::SettingsSaved, cx| this.refresh_snapshot(cx),
        );
        let niches_sub = cx.subscribe(
            &niche_editor,
            |this, _, _: &crate::ui::niches::NichesChanged, cx| this.refresh_snapshot(cx),
        );

        Self {
            core,
            snapshot,
            route: Route::from_env(),
            sidebar_collapsed: false,
            selected_draft_id,
            selected_article_id: None,
            key_name_input,
            key_value_input,
            key_account_input,
            new_key_provider: LlmProvider::Groq,
            status_note: None,
            ingestion_running: false,
            drafting_running: false,
            publishing_draft: None,
            page_token_input,
            page_task_running: false,
            brand_studio,
            niche_editor,
            settings_panel,
            key_setup,
            facebook_setup,
            draft_editor,
            article_query,
            article_page: 0,
            article_images: Default::default(),
            failed_images: Default::default(),
            images_loading: false,
            rereading_article: None,
            reread_done: Default::default(),
            _subscriptions: vec![sub, niches_sub, settings_sub, draft_sub, key_sub, fb_sub],
        }
    }

    fn refresh_snapshot(&mut self, cx: &mut Context<Self>) {
        self.snapshot = self.core.snapshot();
        if self.selected_draft_id.is_none() {
            self.selected_draft_id = self.snapshot.drafts.first().map(|d| d.id);
        }
        self.sync_draft_editor(cx);
        cx.notify();
    }

    /// Hands the selected draft (and publishing state) to the Review Gate editor.
    fn sync_draft_editor(&mut self, cx: &mut Context<Self>) {
        let selected = self
            .selected_draft_id
            .and_then(|id| self.snapshot.drafts.iter().find(|d| d.id == id))
            .or_else(|| self.snapshot.drafts.first())
            .cloned();
        self.selected_draft_id = selected.as_ref().map(|d| d.id);
        let publishing = self.publishing_draft;
        self.draft_editor
            .update(cx, |editor, cx| editor.set_draft(selected, publishing, cx));
        cx.notify();
    }

    fn set_draft_status(
        &mut self,
        id: i64,
        status: DraftStatus,
        reason: Option<&str>,
        done: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.status_note = Some(match self.core.db.update_draft_status(id, status, reason) {
            Ok(_) => done.into(),
            Err(error) => format!("Could not update the draft: {error}").into(),
        });
        self.refresh_snapshot(cx);
    }

    /// Fetches the photos of the article page on screen that are not on this PC yet.
    fn load_page_images(&mut self, cx: &mut Context<Self>) {
        if self.images_loading {
            return;
        }
        let query = self.article_query.read(cx).value().to_string();
        let (visible, ..) = views::visible_articles(&self.snapshot, &query, self.article_page);
        let data_dir = self.core.data_dir.clone();
        let mut wanted = Vec::new();
        // Older saves may hold a site badge or logo instead of a photo.
        for url in visible
            .iter()
            .filter_map(|a| a.image_url.clone())
            .filter(|u| !crate::extraction::images::is_noise(u))
        {
            if self.article_images.contains_key(&url) || self.failed_images.contains(&url) {
                continue;
            }
            match crate::media::cache::cached_article_image(&data_dir, &url) {
                Some(path) => {
                    self.article_images
                        .insert(url, crate::media::cache::CachedImage::load(path));
                }
                None => wanted.push(url),
            }
        }
        if wanted.is_empty() {
            return;
        }
        self.images_loading = true;
        let runtime = self.core.runtime.handle().clone();
        cx.spawn(async move |this, cx| {
            let results = runtime
                .spawn(async move {
                    let client = reqwest::Client::new();
                    let mut set = tokio::task::JoinSet::new();
                    for url in wanted {
                        let (client, data_dir) = (client.clone(), data_dir.clone());
                        set.spawn(async move {
                            let got =
                                crate::media::cache::fetch_article_image(&client, &data_dir, &url)
                                    .await;
                            (url, got.ok().map(crate::media::cache::CachedImage::load))
                        });
                    }
                    let mut out = Vec::new();
                    while let Some(Ok(item)) = set.join_next().await {
                        out.push(item);
                    }
                    out
                })
                .await
                .unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.images_loading = false;
                for (url, path) in results {
                    match path {
                        Some(path) => {
                            this.article_images.insert(url, path);
                        }
                        None => {
                            this.failed_images.insert(url);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens or closes an article. Headline-only and old one-block articles are read
    /// again when opened.
    fn toggle_article(&mut self, article_id: i64, cx: &mut Context<Self>) {
        if self.selected_article_id == Some(article_id) {
            self.selected_article_id = None;
        } else {
            self.selected_article_id = Some(article_id);
            let stale = self
                .snapshot
                .articles
                .iter()
                .find(|a| a.id == article_id)
                .is_some_and(views::article_needs_reread);
            if stale && !self.reread_done.contains(&article_id) {
                self.reread_article(article_id, cx);
            }
        }
        cx.notify();
    }

    fn reread_article(&mut self, article_id: i64, cx: &mut Context<Self>) {
        if self.rereading_article.is_some() {
            return;
        }
        self.rereading_article = Some(article_id);
        self.reread_done.insert(article_id);
        let db = self.core.db.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let client = crate::ingestion::http_client()?;
                    crate::ingestion::refetch_article(&db, &client, article_id, None).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.rereading_article = None;
                this.status_note = Some(match result {
                    Ok(Ok(true)) => "Article read again with the current reader.".into(),
                    Ok(Ok(false)) => {
                        "The page was read but no story text was found. Open the source to read it."
                            .into()
                    }
                    Ok(Err(e)) => format!("Could not read the article again: {e:#}").into(),
                    Err(e) => format!("Reading failed: {e}").into(),
                });
                this.refresh_snapshot(cx);
            });
        })
        .detach();
    }

    fn start_ingestion(&mut self, cx: &mut Context<Self>) {
        if self.ingestion_running {
            return;
        }
        self.ingestion_running = true;
        self.status_note = Some("Ingestion started. Fetching active feeds...".into());
        let db = self.core.db.clone();
        let master_key = self.core.master_key.clone();
        let pool = self.core.ai_pool.clone();
        let lock = self.core.pipeline_lock.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime.spawn(async move {
                let _running = lock.lock().await;
                // New search terms get their language and translations first.
                let translated =
                    crate::ai::prepare_search_terms(&db, &pool, Some(master_key.as_str()), None)
                        .await
                        .unwrap_or_default();
                let report = crate::ingestion::run_ingestion_once(&db, None).await?;
                // New outlets for already-published stories get added to the live posts.
                let live = crate::publisher::sync_live_posts(&db, &master_key)
                    .await
                    .unwrap_or_default();
                anyhow::Ok((report, live, translated))
            }).await;
            let _ = this.update(cx, |this, cx| {
                this.ingestion_running = false;
                let note = match result {
                    Ok(Ok((report, live, translated))) => {
                        let mut note = format!(
                            "Ingestion complete: {} feeds, {} items, {} saved ({} merged into existing stories), {} duplicates, {} fetch failures, {} feed errors.",
                            report.feeds_checked, report.items_seen, report.articles_saved, report.stories_merged,
                            report.duplicates_skipped, report.article_fetch_failures, report.feed_errors
                        );
                        if report.off_topic_skipped > 0 {
                            note.push_str(&format!(" Skipped {} off-topic stories (no topic keyword).", report.off_topic_skipped));
                        }
                        if translated.translations > 0 {
                            note.push_str(&format!(" Translated search terms into {} languages.", translated.translations));
                        }
                        if report.searches_untranslated > 0 {
                            note.push_str(&format!(
                                " Skipped {} searches in other languages: their terms aren't translated yet{}.",
                                report.searches_untranslated,
                                translated.last_error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default()
                            ));
                        }
                        if report.terms_unsearchable > 0 {
                            note.push_str(&format!(
                                " {} search terms are in a language Google News doesn't cover; turn on other languages for them.",
                                report.terms_unsearchable
                            ));
                        }
                        if report.articles_refreshed > 0 {
                            note.push_str(&format!(" Filled in {} headline-only articles.", report.articles_refreshed));
                        }
                        if live.updated > 0 {
                            note.push_str(&format!(" Added new sources to {} live Facebook posts.", live.updated));
                        }
                        note
                    }
                    Ok(Err(error)) => format!("Ingestion failed: {error}"),
                    Err(error) => format!("Ingestion task failed: {error}"),
                };
                this.refresh_snapshot(cx);
                this.status_note = Some(note.into());
                cx.notify();
            });
        }).detach();
    }

    fn start_drafting(&mut self, cx: &mut Context<Self>) {
        if self.drafting_running {
            return;
        }
        self.drafting_running = true;
        self.status_note = Some("Generating drafts with the AI provider chain...".into());
        let db = self.core.db.clone();
        let pool = self.core.ai_pool.clone();
        let master_key = self.core.master_key.clone();
        let lock = self.core.pipeline_lock.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let _running = lock.lock().await;
                    crate::ai::run_drafting_once(&db, &pool, Some(master_key.as_str())).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.drafting_running = false;
                let note = match result {
                    Ok(Ok(report)) if report.candidates == 0 => {
                        "No new articles to draft. Run ingestion first.".to_string()
                    }
                    Ok(Ok(report)) => {
                        let mut note = format!(
                            "Drafting complete: {} of {} articles drafted.",
                            report.drafted, report.candidates
                        );
                        if let Some(error) = report.last_error {
                            note.push_str(&format!(" Stopped early: {error}"));
                        }
                        note
                    }
                    Ok(Err(error)) => format!("Drafting failed: {error}"),
                    Err(error) => format!("Drafting task failed: {error}"),
                };
                this.refresh_snapshot(cx);
                if this.selected_draft_id.is_none() {
                    this.selected_draft_id = this.snapshot.drafts.first().map(|d| d.id);
                }
                this.status_note = Some(note.into());
                cx.notify();
            });
        })
        .detach();
    }

    fn start_publish(&mut self, draft_id: i64, cx: &mut Context<Self>) {
        if self.publishing_draft.is_some() {
            return;
        }
        self.publishing_draft = Some(draft_id);
        self.status_note = Some("Publishing to Facebook...".into());
        self.sync_draft_editor(cx);
        let db = self.core.db.clone();
        let data_dir = self.core.data_dir.clone();
        let master_key = self.core.master_key.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    crate::publisher::publish_draft(&db, &data_dir, &master_key, draft_id).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.publishing_draft = None;
                let note = match result {
                    Ok(Ok(outcome)) => {
                        let mut note = format!(
                            "Published to {} as a {} post (id {}).",
                            outcome.page_name,
                            outcome.post_mode.as_str(),
                            outcome.fb_post_id
                        );
                        if !outcome.warnings.is_empty() {
                            note.push_str(&format!(" Notes: {}", outcome.warnings.join("; ")));
                        }
                        note
                    }
                    Ok(Err(error)) => format!("Publishing failed: {error:#}"),
                    Err(error) => format!("Publishing task failed: {error}"),
                };
                this.refresh_snapshot(cx);
                this.status_note = Some(note.into());
                cx.notify();
            });
        })
        .detach();
    }

    /// Looks up the Page behind a pasted token, then stores the token encrypted.
    fn connect_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_task_running {
            return;
        }
        let token = self.page_token_input.read(cx).value().trim().to_string();
        if token.is_empty() {
            self.status_note = Some("Paste a Page Access Token first.".into());
            cx.notify();
            return;
        }
        self.page_token_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.page_task_running = true;
        self.status_note = Some("Checking the token with Facebook...".into());
        let db = self.core.db.clone();
        let master_key = self.core.master_key.clone();
        let niche_id = self.snapshot.niches.first().map(|n| n.id.clone());
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(crate::publisher::connect::connect_token(
                    db, master_key, niche_id, token,
                ))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.page_task_running = false;
                let note = match result {
                    Ok(Ok(done)) => format!(
                        "Connected {}.{}",
                        done.pages.join(", "),
                        if done.long_lived {
                            " These Page tokens have no expiry date."
                        } else {
                            ""
                        }
                    ),
                    Ok(Err(error)) => format!("Could not connect Page: {error:#}"),
                    Err(error) => format!("Page task failed: {error}"),
                };
                this.refresh_snapshot(cx);
                this.status_note = Some(note.into());
                cx.notify();
            });
        })
        .detach();
    }

    /// Re-checks a connected Page's token and records whether it still works.
    fn check_page(&mut self, page_row_id: String, cx: &mut Context<Self>) {
        if self.page_task_running {
            return;
        }
        self.page_task_running = true;
        let db = self.core.db.clone();
        let master_key = self.core.master_key.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let (page, envelope) = db
                        .facebook_page_with_token(&page_row_id)?
                        .ok_or_else(|| anyhow::anyhow!("Page was removed"))?;
                    let token = crate::crypto::decrypt_envelope(&envelope, &master_key)?;
                    let client = reqwest::Client::new();
                    let checked = crate::publisher::fetch_page_identity(
                        &client,
                        &page.graph_api_version,
                        &token,
                    )
                    .await;
                    db.set_page_validation(
                        &page_row_id,
                        if checked.is_ok() { "valid" } else { "invalid" },
                    )?;
                    anyhow::Ok((page.page_name, checked.err().map(|e| format!("{e:#}"))))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.page_task_running = false;
                let note = match result {
                    Ok(Ok((name, None))) => format!("Token for \"{name}\" is valid."),
                    Ok(Ok((name, Some(error)))) => {
                        format!("Token for \"{name}\" no longer works: {error}")
                    }
                    Ok(Err(error)) => format!("Could not check Page: {error:#}"),
                    Err(error) => format!("Page task failed: {error}"),
                };
                this.refresh_snapshot(cx);
                this.status_note = Some(note.into());
                cx.notify();
            });
        })
        .detach();
    }

    fn save_ai_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let provider = self.new_key_provider;
        let name = self.key_name_input.read(cx).value().trim().to_string();
        let api_key = self.key_value_input.read(cx).value().trim().to_string();
        let account_id = self.key_account_input.read(cx).value().trim().to_string();
        if api_key.is_empty() {
            self.status_note = Some("Paste an API key first.".into());
            cx.notify();
            return;
        }
        if provider == LlmProvider::Cloudflare && account_id.is_empty() {
            // Ask Cloudflare which account the token belongs to instead of making the
            // person look it up.
            self.status_note = Some("Looking up your Cloudflare account...".into());
            cx.notify();
            let runtime = self.core.runtime.handle().clone();
            let token = api_key.clone();
            let account_input = self.key_account_input.clone();
            cx.spawn_in(window, async move |this, cx| {
                let result = runtime
                    .spawn(async move { crate::ai::key_check::verify(LlmProvider::Cloudflare, &token).await })
                    .await;
                let _ = this.update_in(cx, |this, window, cx| match result {
                    Ok(Ok(verified)) if verified.account_id.is_some() => {
                        let id = verified.account_id.unwrap_or_default();
                        account_input.update(cx, |state, cx| state.set_value(id, window, cx));
                        this.save_ai_key(window, cx);
                    }
                    Ok(Ok(_)) => {
                        this.status_note = Some("Cloudflare accepted the token but did not name an account. Paste the account ID from the dashboard.".into());
                        cx.notify();
                    }
                    Ok(Err(e)) => {
                        this.status_note = Some(format!("{e:#}").into());
                        cx.notify();
                    }
                    Err(e) => {
                        this.status_note = Some(format!("Could not check the token: {e}").into());
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        let label = if name.is_empty() {
            format!(
                "{}-{}",
                provider.as_str(),
                self.snapshot
                    .ai_keys
                    .iter()
                    .filter(|k| k.provider == provider)
                    .count()
                    + 1
            )
        } else {
            name
        };
        let ext = (!account_id.is_empty()).then(|| serde_json::json!({ "account_id": account_id }));
        match self.core.db.save_ai_secret(
            provider,
            &label,
            &api_key,
            self.core.master_key.as_str(),
            ext.as_ref(),
        ) {
            Ok(_) => {
                for input in [
                    &self.key_name_input,
                    &self.key_value_input,
                    &self.key_account_input,
                ] {
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
                self.refresh_snapshot(cx);
                self.status_note = Some(
                    format!("Saved {} key \"{label}\" (encrypted).", provider.as_str()).into(),
                );
            }
            Err(error) => self.status_note = Some(format!("Could not save key: {error}").into()),
        }
        cx.notify();
    }

    fn nav_item(
        &self,
        label: &'static str,
        icon: IconName,
        target: Route,
        cx: &mut Context<Self>,
    ) -> SidebarMenuItem {
        SidebarMenuItem::new(label)
            .icon(icon)
            .active(self.route == target)
            .on_click(cx.listener(move |this, _, window, cx| this.navigate(target, window, cx)))
    }

    /// Switches screens, reloading editors that keep their own copy of the data.
    fn navigate(&mut self, target: Route, window: &mut Window, cx: &mut Context<Self>) {
        if self.route != target {
            match target {
                Route::NichesAndFeeds => self
                    .niche_editor
                    .update(cx, |editor, cx| editor.reload(None, window, cx)),
                Route::FacebookSettings => self
                    .settings_panel
                    .update(cx, |panel, cx| panel.reload(window, cx)),
                Route::BrandStudio => self
                    .brand_studio
                    .update(cx, |studio, cx| studio.reload(None, window, cx)),
                _ => {}
            }
        }
        self.route = target;
        cx.notify();
    }
}

/// The Syndicate logo, compiled into the binary.
fn app_logo() -> std::sync::Arc<Image> {
    static LOGO: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        std::sync::Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../assets/brand/syndicate-64.png").to_vec(),
        ))
    })
    .clone()
}

fn open_external_url(raw_url: &str) -> anyhow::Result<()> {
    let parsed = url::Url::parse(raw_url)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        anyhow::bail!("Only HTTP and HTTPS article links can be opened.");
    }
    let url = parsed.as_str();
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("cmd.exe");
        // `start` treats its first quoted argument as the window title. Pass an
        // empty title, then let std::process quote the URL as a single argument.
        // Do not add literal quote characters here: that double-quotes the URL
        // for cmd.exe and can turn it into an invalid filesystem path.
        command.args(["/C", "start", ""]).arg(url);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    command.spawn()?;
    Ok(())
}

impl Render for SyndicateShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon_collapsed = self.sidebar_collapsed;
        let is_dark = cx.theme().mode == ThemeMode::Dark;

        let menu = SidebarMenu::new().children([
            self.nav_item("Overview", IconName::LayoutDashboard, Route::Overview, cx),
            self.nav_item("Niches & Feeds", IconName::Globe, Route::NichesAndFeeds, cx),
            self.nav_item("Review Gate", IconName::Inbox, Route::ReviewGate, cx),
            self.nav_item("Brand Studio", IconName::Palette, Route::BrandStudio, cx),
            self.nav_item("AI Providers", IconName::Bot, Route::AiProviders, cx),
            self.nav_item(
                "Facebook & Settings",
                IconName::Settings,
                Route::FacebookSettings,
                cx,
            ),
        ]);

        let db_display = self
            .core
            .db
            .db_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| ":memory:".to_string());

        let entity_handle = cx.entity().downgrade();
        let entity_select_article = entity_handle.clone();
        let entity_open_article = entity_handle.clone();
        let entity_generate = entity_handle.clone();
        let entity_select_draft = entity_handle.clone();

        h_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                Sidebar::new("syndicate-sidebar")
                    .collapsible(SidebarCollapsible::Icon)
                    .collapsed(self.sidebar_collapsed)
                    .w(px(240.))
                    .header(
                        SidebarHeader::new()
                            .child(img(app_logo()).size_8().flex_shrink_0())
                            .when(!icon_collapsed, |this| {
                                this.child(
                                    v_flex()
                                        .flex_1()
                                        .overflow_hidden()
                                        .child(crate::ui::fonts::display_text("Syndicate").text_lg().line_height(px(22.)))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child("Facebook Page studio"),
                                        ),
                                )
                            }),
                    )
                    .child(SidebarGroup::new("Workspace").child(menu))
                    .footer(
                        SidebarFooter::new().child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(IconName::HardDrive)
                                .when(!icon_collapsed, |this| {
                                    this.child(div().text_xs().child("Local SQLite • $0"))
                                }),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .p_5()
                    .gap_4()
                    .child(
                        h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        SidebarToggleButton::new()
                                            .collapsed(icon_collapsed)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.sidebar_collapsed = !this.sidebar_collapsed;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        v_flex()
                                            .child(crate::ui::fonts::display_text(self.route.title()).text_2xl().line_height(px(30.)))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(self.route.subtitle()),
                                            ),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("refresh-btn")
                                            .small()
                                            .icon(IconName::RefreshCw)
                                            .label("Refresh")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.refresh_snapshot(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("theme-btn")
                                            .small()
                                            .icon(if is_dark { IconName::Sun } else { IconName::Moon })
                                            .label(if is_dark { "Light" } else { "Dark" })
                                            .on_click(move |_, _, cx| {
                                                let next = if cx.theme().mode == ThemeMode::Dark {
                                                    ThemeMode::Light
                                                } else {
                                                    ThemeMode::Dark
                                                };
                                                Theme::change(next, None, cx);
                                            }),
                                    ),
                            ),
                    )
                    .when_some(self.status_note.clone(), |this, note| {
                        this.child(
                            div()
                                .px_3()
                                .py_1p5()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().border)
                                .text_xs()
                                .child(note),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .child(match self.route {
                                Route::Overview => {
                                    let nav = cx.entity().downgrade();
                                    let search = cx.entity().downgrade();
                                    let write = cx.entity().downgrade();
                                    views::render_overview(
                                        &self.snapshot,
                                        views::OverviewActions {
                                            navigate: move |route, window: &mut Window, cx: &mut App| {
                                                if let Some(view) = nav.upgrade() {
                                                    view.update(cx, |this, cx| this.navigate(route, window, cx));
                                                }
                                            },
                                            search: move |_: &mut Window, cx: &mut App| {
                                                if let Some(view) = search.upgrade() {
                                                    view.update(cx, |this, cx| this.start_ingestion(cx));
                                                }
                                            },
                                            write: move |_: &mut Window, cx: &mut App| {
                                                if let Some(view) = write.upgrade() {
                                                    view.update(cx, |this, cx| this.start_drafting(cx));
                                                }
                                            },
                                            searching: self.ingestion_running,
                                            writing: self.drafting_running,
                                        },
                                        cx,
                                    )
                                    .into_any_element()
                                }
                                Route::NichesAndFeeds => {
                                    let run_ingestion_entity = cx.entity().downgrade();
                                    let page_entity = cx.entity().downgrade();
                                    let reread_entity = cx.entity().downgrade();
                                    self.load_page_images(cx);
                                    views::render_niches_and_feeds(
                                        &self.snapshot,
                                        self.niche_editor.clone().into_any_element(),
                                        &self.article_query,
                                        self.article_page,
                                        move |page, _, cx| {
                                            if let Some(view) = page_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    this.article_page = page;
                                                    cx.notify();
                                                });
                                            }
                                        },
                                        move |_, cx| {
                                            if let Some(view) = run_ingestion_entity.upgrade() {
                                                view.update(cx, |this, cx| this.start_ingestion(cx));
                                            }
                                        },
                                        move |article_id, _, cx| {
                                            if let Some(view) = entity_select_article.upgrade() {
                                                view.update(cx, |this, cx| this.toggle_article(article_id, cx));
                                            }
                                        },
                                        move |url, _, cx| {
                                            let result = open_external_url(&url);
                                            if let Some(view) = entity_open_article.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    this.status_note = Some(match result {
                                                        Ok(()) => "Opening original article in your browser.".into(),
                                                        Err(error) => format!("Could not open article source: {error}").into(),
                                                    });
                                                    cx.notify();
                                                });
                                            }
                                        },
                                        move |article_id, _, cx| {
                                            if let Some(view) = reread_entity.upgrade() {
                                                view.update(cx, |this, cx| this.reread_article(article_id, cx));
                                            }
                                        },
                                        &self.article_images,
                                        self.rereading_article,
                                        self.selected_article_id,
                                        self.ingestion_running,
                                        cx,
                                    ).into_any_element()
                                }
                                Route::ReviewGate => views::render_review_gate(
                                    &self.snapshot,
                                    self.selected_draft_id,
                                    self.drafting_running,
                                    move |_, cx| {
                                        if let Some(view) = entity_generate.upgrade() {
                                            view.update(cx, |this, cx| this.start_drafting(cx));
                                        }
                                    },
                                    move |id, _, cx| {
                                        if let Some(view) = entity_select_draft.upgrade() {
                                            view.update(cx, |this, cx| {
                                                this.selected_draft_id = Some(id);
                                                this.sync_draft_editor(cx);
                                            });
                                        }
                                    },
                                    self.draft_editor.clone().into_any_element(),
                                    cx,
                                )
                                .into_any_element(),
                                Route::BrandStudio => self.brand_studio.clone().into_any_element(),
                                Route::AiProviders => {
                                    let pick_entity = cx.entity().downgrade();
                                    let save_entity = cx.entity().downgrade();
                                    let toggle_entity = cx.entity().downgrade();
                                    let delete_entity = cx.entity().downgrade();
                                    let providers = views::render_ai_providers(
                                        &self.snapshot,
                                        views::AiKeyForm {
                                            provider: self.new_key_provider,
                                            name: &self.key_name_input,
                                            key: &self.key_value_input,
                                            account: &self.key_account_input,
                                        },
                                        move |provider, _, cx| {
                                            if let Some(view) = pick_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    this.new_key_provider = provider;
                                                    cx.notify();
                                                });
                                            }
                                        },
                                        move |window, cx| {
                                            if let Some(view) = save_entity.upgrade() {
                                                view.update(cx, |this, cx| this.save_ai_key(window, cx));
                                            }
                                        },
                                        move |id, active, _, cx| {
                                            if let Some(view) = toggle_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let note = match this.core.db.set_ai_secret_active(id, active) {
                                                        Ok(_) => if active { "Key resumed." } else { "Key paused." }.to_string(),
                                                        Err(error) => format!("Could not update key: {error}"),
                                                    };
                                                    this.refresh_snapshot(cx);
                                                    this.status_note = Some(note.into());
                                                });
                                            }
                                        },
                                        move |id, _, cx| {
                                            if let Some(view) = delete_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let note = match this.core.db.delete_ai_secret(id) {
                                                        Ok(_) => "Key removed from the vault.".to_string(),
                                                        Err(error) => format!("Could not remove key: {error}"),
                                                    };
                                                    this.refresh_snapshot(cx);
                                                    this.status_note = Some(note.into());
                                                });
                                            }
                                        },
                                        cx,
                                    );
                                    v_flex()
                                        .gap_4()
                                        .child(self.key_setup.clone())
                                        .child(providers)
                                        .into_any_element()
                                }
                                Route::FacebookSettings => {
                                    let connect_entity = cx.entity().downgrade();
                                    let check_entity = cx.entity().downgrade();
                                    let remove_entity = cx.entity().downgrade();
                                    let automation_entity = cx.entity().downgrade();
                                    let settings_panel = self.settings_panel.clone();
                                    v_flex().gap_4().child(self.facebook_setup.clone()).child(views::render_facebook_settings(
                                        &self.snapshot,
                                        db_display,
                                        &self.page_token_input,
                                        self.page_task_running,
                                        move |window, cx| {
                                            if let Some(view) = connect_entity.upgrade() {
                                                view.update(cx, |this, cx| this.connect_page(window, cx));
                                            }
                                        },
                                        move |id, _, cx| {
                                            if let Some(view) = check_entity.upgrade() {
                                                view.update(cx, |this, cx| this.check_page(id, cx));
                                            }
                                        },
                                        move |id, _, cx| {
                                            if let Some(view) = remove_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let note = match this.core.db.delete_facebook_page(&id) {
                                                        Ok(_) => "Facebook Page disconnected and its token deleted.".to_string(),
                                                        Err(error) => format!("Could not remove Page: {error}"),
                                                    };
                                                    this.refresh_snapshot(cx);
                                                    this.status_note = Some(note.into());
                                                });
                                            }
                                        },
                                        move |enable, _, cx| {
                                            if let Some(view) = automation_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let note = match this.core.db.set_setting(
                                                        "scheduler.enabled",
                                                        if enable { "true" } else { "false" },
                                                        "boolean",
                                                    ) {
                                                        Ok(()) if enable => "Automation on: the first run starts within a minute.".to_string(),
                                                        Ok(()) => "Automation off.".to_string(),
                                                        Err(error) => format!("Could not change automation: {error}"),
                                                    };
                                                    this.refresh_snapshot(cx);
                                                    this.status_note = Some(note.into());
                                                });
                                            }
                                        },
                                        cx,
                                    ))
                                    .child(settings_panel)
                                    .into_any_element()
                                }
                            }),
                    ),
            )
    }
}
