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
    key_base_url_input: Entity<InputState>,
    key_model_input: Entity<InputState>,
    /// The provider whose model list is open on the AI Providers screen.
    model_picker: Option<LlmProvider>,
    models_refreshing: bool,
    new_key_provider: LlmProvider,
    status_note: Option<SharedString>,
    ingestion_running: bool,
    drafting_running: bool,
    publishing_draft: Option<i64>,
    page_token_input: Entity<InputState>,
    page_task_running: bool,
    brand_studio: Entity<crate::ui::brand::BrandStudio>,
    niche_editor: Entity<crate::ui::niches::NicheEditor>,
    posting_editor: Entity<crate::ui::posting::PostingEditor>,
    settings_panel: Entity<crate::ui::settings::SettingsPanel>,
    key_setup: Entity<crate::ui::key_setup::KeySetup>,
    facebook_setup: Entity<crate::ui::facebook_setup::FacebookSetup>,
    draft_editor: Entity<crate::ui::draft_editor::DraftEditor>,
    article_query: Entity<InputState>,
    article_page: usize,
    article_filter: views::ArticleFilter,
    block_menu: Option<i64>,
    /// Article photo URL -> its copy on this PC.
    article_images: std::collections::HashMap<String, crate::media::cache::CachedImage>,
    /// Photo URLs that could not be fetched this session (not retried).
    failed_images: std::collections::HashSet<String>,
    images_loading: bool,
    rereading_article: Option<i64>,
    /// Articles already read again this session, so a short one-paragraph story is not
    /// fetched on every open.
    reread_done: std::collections::HashSet<i64>,
    /// "system" (follow Windows), "light" or "dark".
    theme_choice: &'static str,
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

        let key_base_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(
                "Base URL, e.g. https://openrouter.ai/api/v1 or http://localhost:1234/v1",
            )
        });
        let key_model_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Model (optional: the best listed one is used)")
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
        let posting_editor = {
            let db = core.db.clone();
            cx.new(|cx| crate::ui::posting::PostingEditor::new(db, window, cx))
        };
        let posting_sub = cx.subscribe(
            &posting_editor,
            |this, _, _: &crate::ui::niches::NichesChanged, cx| this.refresh_snapshot(cx),
        );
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
                    Some("Rejected in Post Review"),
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
            |this, _, saved: &crate::ui::key_setup::KeySaved, cx| {
                this.refresh_snapshot(cx);
                this.refresh_models(Some(saved.0), cx);
            },
        );
        let settings_sub = cx.subscribe(
            &settings_panel,
            |this, _, _: &crate::ui::settings::SettingsSaved, cx| this.refresh_snapshot(cx),
        );
        let niches_sub = cx.subscribe(
            &niche_editor,
            |this, _, _: &crate::ui::niches::NichesChanged, cx| this.refresh_snapshot(cx),
        );
        let theme_choice = match core.db.get_setting(THEME_SETTING).ok().flatten().as_deref() {
            Some("light") => "light",
            Some("dark") => "dark",
            _ => "system",
        };
        apply_theme(theme_choice, window, cx);
        let appearance_sub = cx.observe_window_appearance(window, |this: &mut Self, window, cx| {
            if this.theme_choice == "system" {
                apply_theme("system", window, cx);
            }
        });

        let mut this = Self {
            core,
            snapshot,
            route: Route::from_env(),
            sidebar_collapsed: false,
            selected_draft_id,
            selected_article_id: None,
            key_name_input,
            key_value_input,
            key_account_input,
            key_base_url_input,
            key_model_input,
            model_picker: None,
            models_refreshing: false,
            new_key_provider: LlmProvider::Groq,
            status_note: None,
            ingestion_running: false,
            drafting_running: false,
            publishing_draft: None,
            page_token_input,
            page_task_running: false,
            brand_studio,
            niche_editor,
            posting_editor,
            settings_panel,
            key_setup,
            facebook_setup,
            draft_editor,
            article_query,
            article_page: 0,
            article_filter: Default::default(),
            block_menu: None,
            article_images: Default::default(),
            failed_images: Default::default(),
            images_loading: false,
            rereading_article: None,
            reread_done: Default::default(),
            theme_choice,
            _subscriptions: vec![
                appearance_sub,
                sub,
                niches_sub,
                posting_sub,
                settings_sub,
                draft_sub,
                key_sub,
                fb_sub,
            ],
        };
        // First start with keys but no model lists yet (keys saved by an older version).
        if this.snapshot.model_lists.is_empty() && !this.snapshot.ai_keys.is_empty() {
            this.refresh_models(None, cx);
        }
        this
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

    fn help_action(&mut self, action: views::HelpAction, cx: &mut Context<Self>) {
        match action {
            views::HelpAction::OpenLogs => {
                let dir = crate::logging::logs_dir(&self.core.data_dir);
                self.status_note = match std::fs::create_dir_all(&dir) {
                    Ok(()) => {
                        cx.open_with_system(&dir);
                        None
                    }
                    Err(error) => Some(format!("Could not open the logs folder: {error}").into()),
                };
            }
            views::HelpAction::Send(kind) => {
                let os = crate::feedback::os_version();
                match crate::feedback::issue_url(crate::feedback::REPOSITORY, kind, &os) {
                    Some(url) => cx.open_url(&url),
                    None => {
                        cx.write_to_clipboard(ClipboardItem::new_string(format!(
                            "Syndicate {}\n{os}",
                            env!("CARGO_PKG_VERSION")
                        )));
                        self.status_note = Some("This build has no GitHub address yet, so your Syndicate and Windows versions were copied to the clipboard instead.".into());
                    }
                }
            }
        }
        cx.notify();
    }

    fn article_action(&mut self, action: views::ArticleAction, cx: &mut Context<Self>) {
        use views::ArticleAction;
        match action {
            ArticleAction::Copy { text, what } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status_note = Some(format!("{what} copied to the clipboard.").into());
            }
            ArticleAction::Remove(id) => {
                self.status_note = Some(match self.core.db.remove_article(id) {
                    Ok(_) => "Article removed. The next search won't save it again.".into(),
                    Err(error) => format!("Could not remove the article: {error}").into(),
                });
                if self.selected_article_id == Some(id) {
                    self.selected_article_id = None;
                }
                self.refresh_snapshot(cx);
            }
            ArticleAction::BlockMenu(id) => self.block_menu = id,
            ArticleAction::Block {
                article_id,
                niche_id,
            } => {
                self.block_menu = None;
                let Some(article) = self
                    .snapshot
                    .articles
                    .iter()
                    .find(|a| a.id == article_id)
                    .cloned()
                else {
                    return;
                };
                let (domain, label) = views::article_site(&article);
                let scope = match niche_id.as_deref() {
                    None => "all niches".to_string(),
                    Some(id) => self
                        .snapshot
                        .niches
                        .iter()
                        .find(|n| n.id == id)
                        .map_or_else(|| "this niche".to_string(), |n| n.name.clone()),
                };
                self.status_note = Some(
                    match self.core.db.block_source(
                        niche_id.as_deref(),
                        domain.as_deref(),
                        Some(&article.source_name),
                    ) {
                        Ok(n) => format!(
                            "Blocked {label} for {scope}. Took out {n} saved {}. Unblock it in the niche's Blocked Sites.",
                            if n == 1 { "story" } else { "stories" }
                        ),
                        Err(error) => format!("Could not block the site: {error}"),
                    }
                    .into(),
                );
                self.refresh_snapshot(cx);
                self.niche_editor
                    .update(cx, |editor, cx| editor.reload_blocks(cx));
            }
            ArticleAction::Filter(filter) => {
                self.article_filter = filter;
                self.article_page = 0;
            }
            ArticleAction::LoadMore => {
                let query = self.article_query.read(cx).value().to_string();
                let (_, _, page, pages) = views::visible_articles(
                    &self.snapshot,
                    &query,
                    &self.article_filter,
                    self.article_page,
                );
                if page + 1 >= pages {
                    return;
                }
                self.article_page = page + 1;
            }
        }
        cx.notify();
    }

    /// Fetches the photos of the article page on screen that are not on this PC yet.
    fn load_page_images(&mut self, cx: &mut Context<Self>) {
        if self.images_loading {
            return;
        }
        let query = self.article_query.read(cx).value().to_string();
        let (visible, ..) = views::visible_articles(
            &self.snapshot,
            &query,
            &self.article_filter,
            self.article_page,
        );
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
        self.status_note = Some(
            "Searching. New stories appear in the Article Library as they are saved...".into(),
        );
        // Stories can be weeks old, so put what this search finds on top.
        self.article_filter.newly_found_first = true;
        self.article_page = 0;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                let running = this.update(cx, |this, cx| {
                    if this.ingestion_running {
                        this.snapshot.articles = this.core.articles();
                        cx.notify();
                    }
                    this.ingestion_running
                });
                if !running.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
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
                        if !report.empty_searches.is_empty() {
                            note.push_str(&format!(
                                " Google News has no stories for {}; try other words, or the language's own alphabet.",
                                report.empty_searches.join(", ")
                            ));
                        }
                        if report.blocked_skipped > 0 {
                            note.push_str(&format!(" Skipped {} stories from blocked sites.", report.blocked_skipped));
                        }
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
        let base_url = self.key_base_url_input.read(cx).value().trim().to_string();
        let model = self.key_model_input.read(cx).value().trim().to_string();
        if provider == LlmProvider::Custom && !base_url.starts_with("http") {
            self.status_note =
                Some("Give the provider's base URL, starting with http:// or https://.".into());
            cx.notify();
            return;
        }
        if api_key.is_empty() && provider != LlmProvider::Custom {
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
        let ext = if provider == LlmProvider::Custom {
            Some(serde_json::json!({ "base_url": base_url.trim_end_matches('/') }))
        } else {
            (!account_id.is_empty()).then(|| serde_json::json!({ "account_id": account_id }))
        };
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
                    &self.key_base_url_input,
                    &self.key_model_input,
                ] {
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
                if !model.is_empty() {
                    let _ = crate::ai::models::choose_model(&self.core.db, provider, Some(&model));
                }
                self.refresh_snapshot(cx);
                self.status_note = Some(
                    format!(
                        "Saved {} key \"{label}\" (encrypted). Fetching its model list...",
                        provider.as_str()
                    )
                    .into(),
                );
                self.refresh_models(Some(provider), cx);
            }
            Err(error) => self.status_note = Some(format!("Could not save key: {error}").into()),
        }
        cx.notify();
    }

    fn model_action(&mut self, action: views::ModelAction, cx: &mut Context<Self>) {
        match action {
            views::ModelAction::Open(provider) => self.model_picker = provider,
            views::ModelAction::Refresh => self.refresh_models(None, cx),
            views::ModelAction::Choose(provider, model) => {
                self.model_picker = None;
                self.status_note =
                    Some(
                        match crate::ai::models::choose_model(
                            &self.core.db,
                            provider,
                            model.as_deref(),
                        ) {
                            Ok(()) => match model {
                                Some(m) => format!(
                                    "{} now drafts with {m}.",
                                    views::provider_label(provider)
                                ),
                                None => format!(
                                    "{} uses the best model on its list again.",
                                    views::provider_label(provider)
                                ),
                            },
                            Err(e) => format!("Could not change the model: {e}"),
                        }
                        .into(),
                    );
                self.refresh_snapshot(cx);
            }
        }
        cx.notify();
    }

    /// Fetches the model lists (of one provider, or all with keys) in the background.
    fn refresh_models(&mut self, only: Option<LlmProvider>, cx: &mut Context<Self>) {
        if self.models_refreshing {
            return;
        }
        self.models_refreshing = true;
        cx.notify();
        let db = self.core.db.clone();
        let master_key = self.core.master_key.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let accounts =
                        crate::ai::drafting::load_provider_accounts(&db, Some(master_key.as_str()));
                    crate::ai::models::refresh_model_lists(&db, &accounts, only).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.models_refreshing = false;
                this.status_note = Some(
                    match result {
                        Ok(report) => {
                            let mut parts: Vec<String> = report
                                .updated
                                .iter()
                                .map(|(p, n, model)| {
                                    format!(
                                        "{}: {n} models, using {}",
                                        crate::ui::views::provider_label(*p),
                                        model.as_deref().unwrap_or("none")
                                    )
                                })
                                .collect();
                            parts.extend(report.failed.iter().map(|(p, e)| {
                                format!(
                                    "{}: could not list models ({e})",
                                    crate::ui::views::provider_label(*p)
                                )
                            }));
                            if parts.is_empty() {
                                "No AI keys to list models for yet.".to_string()
                            } else {
                                format!("Model lists updated. {}.", parts.join("; "))
                            }
                        }
                        Err(e) => format!("Could not fetch model lists: {e}"),
                    }
                    .into(),
                );
                this.refresh_snapshot(cx);
            });
        })
        .detach();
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
                Route::Settings => self
                    .settings_panel
                    .update(cx, |panel, cx| panel.reload(window, cx)),
                Route::FacebookSettings => self
                    .posting_editor
                    .update(cx, |editor, cx| editor.reload(None, window, cx)),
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

const THEME_SETTING: &str = "ui.theme";

/// Applies a theme choice: "light", "dark", or anything else to follow Windows.
fn apply_theme(choice: &str, window: &mut Window, cx: &mut App) {
    match choice {
        "light" => Theme::change(ThemeMode::Light, Some(window), cx),
        "dark" => Theme::change(ThemeMode::Dark, Some(window), cx),
        _ => Theme::sync_system_appearance(Some(window), cx),
    }
}

impl Render for SyndicateShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon_collapsed = self.sidebar_collapsed;
        let is_dark = cx.theme().mode == ThemeMode::Dark;

        let menu = SidebarMenu::new().children([
            self.nav_item("Overview", IconName::LayoutDashboard, Route::Overview, cx),
            self.nav_item("Niches & Feeds", IconName::Globe, Route::NichesAndFeeds, cx),
            self.nav_item("Post Review", IconName::Inbox, Route::ReviewGate, cx),
            self.nav_item("Brand Studio", IconName::Palette, Route::BrandStudio, cx),
            self.nav_item("AI Providers", IconName::Bot, Route::AiProviders, cx),
            self.nav_item("Facebook", IconName::ThumbsUp, Route::FacebookSettings, cx),
            self.nav_item("Settings", IconName::Settings, Route::Settings, cx),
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
                                    .child({
                                        // System -> Light -> Dark -> System.
                                        let (icon, label, tip) = match self.theme_choice {
                                            "light" => (IconName::Sun, "Light", "Light theme. Click for dark."),
                                            "dark" => (IconName::Moon, "Dark", "Dark theme. Click to follow Windows."),
                                            _ => (
                                                if is_dark { IconName::Moon } else { IconName::Sun },
                                                "Auto",
                                                "Follows the Windows light or dark setting. Click for light.",
                                            ),
                                        };
                                        Button::new("theme-btn")
                                            .small()
                                            .icon(icon)
                                            .label(label)
                                            .tooltip(tip)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let next = match this.theme_choice {
                                                    "system" => "light",
                                                    "light" => "dark",
                                                    _ => "system",
                                                };
                                                this.theme_choice = next;
                                                let _ = this.core.db.set_setting(THEME_SETTING, next, "string");
                                                apply_theme(next, window, cx);
                                                cx.notify();
                                            }))
                                    }),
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
                                    let action_entity = cx.entity().downgrade();
                                    let reread_entity = cx.entity().downgrade();
                                    self.load_page_images(cx);
                                    views::render_niches_and_feeds(
                                        &self.snapshot,
                                        self.niche_editor.clone().into_any_element(),
                                        &self.article_query,
                                        &self.article_filter,
                                        self.article_page,
                                        self.block_menu,
                                        move |action, _, cx| {
                                            if let Some(view) = action_entity.upgrade() {
                                                view.update(cx, |this, cx| this.article_action(action, cx));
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
                                    let model_entity = cx.entity().downgrade();
                                    let providers = views::render_ai_providers(
                                        &self.snapshot,
                                        views::AiKeyForm {
                                            provider: self.new_key_provider,
                                            name: &self.key_name_input,
                                            key: &self.key_value_input,
                                            account: &self.key_account_input,
                                            base_url: &self.key_base_url_input,
                                            model: &self.key_model_input,
                                        },
                                        self.model_picker,
                                        self.models_refreshing,
                                        move |action, _, cx| {
                                            if let Some(view) = model_entity.upgrade() {
                                                view.update(cx, |this, cx| this.model_action(action, cx));
                                            }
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
                                    let assign_entity = cx.entity().downgrade();
                                    v_flex().gap_4().child(self.facebook_setup.clone()).child(views::render_facebook_pages(
                                        &self.snapshot,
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
                                        move |id, niche, _, cx| {
                                            if let Some(view) = assign_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let note = match this.core.db.set_page_niche(&id, niche.as_deref()) {
                                                        Ok(_) if niche.is_some() => "The Page now posts this niche's drafts.".to_string(),
                                                        Ok(_) => "The Page no longer posts for a niche.".to_string(),
                                                        Err(error) => format!("Could not change the Page: {error}"),
                                                    };
                                                    this.refresh_snapshot(cx);
                                                    this.status_note = Some(note.into());
                                                });
                                            }
                                        },
                                        cx,
                                    ))
                                    .child(self.posting_editor.clone())
                                    .into_any_element()
                                }
                                Route::Settings => {
                                    let automation_entity = cx.entity().downgrade();
                                    v_flex().gap_4().child(views::render_app_settings(
                                        &self.snapshot,
                                        db_display,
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
                                    .child(self.settings_panel.clone())
                                    .child(views::render_help(
                                        {
                                            let view = cx.entity().downgrade();
                                            move |action, _, cx| {
                                                let _ = view.update(cx, |this, cx| {
                                                    this.help_action(action, cx)
                                                });
                                            }
                                        },
                                        cx,
                                    ))
                                    .child(views::render_about(cx))
                                    .into_any_element()
                                }
                            }),
                    ),
            )
    }
}
