//! Main GPUI Kit desktop window shell for Syndicate.
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable, Theme, ThemeMode,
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
use crate::domain::{DraftStatus, LlmProvider, NicheSearchTerm};
use crate::ui::views;

pub struct SyndicateShell {
    core: SyndicateCore,
    snapshot: AppSnapshot,
    route: Route,
    sidebar_collapsed: bool,
    selected_draft_id: Option<i64>,
    selected_article_id: Option<i64>,
    query_input: Entity<InputState>,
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
    _subscriptions: Vec<Subscription>,
}

impl SyndicateShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let core = SyndicateCore::initialize().expect("failed to initialize Syndicate local core");
        let snapshot = core.snapshot();
        let selected_draft_id = snapshot.drafts.first().map(|d| d.id);

        let query_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("e.g. \"open source AI\" OR \"local LLM\"")
        });

        let key_name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Label, e.g. groq-personal-1"));
        let key_value_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Paste API key (stored encrypted)")
        });
        let key_account_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Cloudflare account ID (Cloudflare only)")
        });

        let page_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Paste a Facebook Page Access Token (stored encrypted)")
        });

        let sub = cx.subscribe_in(&query_input, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });

        let brand_studio = {
            let db = core.db.clone();
            let data_dir = core.data_dir.clone();
            let runtime = core.runtime.handle().clone();
            cx.new(|cx| crate::ui::brand::BrandStudio::new(db, data_dir, runtime, window, cx))
        };

        Self {
            core,
            snapshot,
            route: Route::from_env(),
            sidebar_collapsed: false,
            selected_draft_id,
            selected_article_id: None,
            query_input,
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
            _subscriptions: vec![sub],
        }
    }

    fn refresh_snapshot(&mut self, cx: &mut Context<Self>) {
        self.snapshot = self.core.snapshot();
        if self.selected_draft_id.is_none() {
            self.selected_draft_id = self.snapshot.drafts.first().map(|d| d.id);
        }
        self.status_note = Some("Refreshed local SQLite snapshot.".into());
        cx.notify();
    }

    fn start_ingestion(&mut self, cx: &mut Context<Self>) {
        if self.ingestion_running {
            return;
        }
        self.ingestion_running = true;
        self.status_note = Some("Ingestion started. Fetching active feeds...".into());
        let db = self.core.db.clone();
        let master_key = self.core.master_key.clone();
        let lock = self.core.pipeline_lock.clone();
        let runtime = self.core.runtime.handle().clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime.spawn(async move {
                let _running = lock.lock().await;
                let report = crate::ingestion::run_ingestion_once(&db, None).await?;
                // New outlets for already-published stories get added to the live posts.
                let live = crate::publisher::sync_live_posts(&db, &master_key)
                    .await
                    .unwrap_or_default();
                anyhow::Ok((report, live))
            }).await;
            let _ = this.update(cx, |this, cx| {
                this.ingestion_running = false;
                let note = match result {
                    Ok(Ok((report, live))) => {
                        let mut note = format!(
                            "Ingestion complete: {} feeds, {} items, {} saved ({} merged into existing stories), {} duplicates, {} fetch failures, {} feed errors.",
                            report.feeds_checked, report.items_seen, report.articles_saved, report.stories_merged,
                            report.duplicates_skipped, report.article_fetch_failures, report.feed_errors
                        );
                        if live.updated > 0 {
                            note.push_str(&format!(" Added new sources to {} live Facebook posts.", live.updated));
                        }
                        note
                    }
                    Ok(Err(error)) => format!("Ingestion failed: {error}"),
                    Err(error) => format!("Ingestion task failed: {error}"),
                };
                this.snapshot = this.core.snapshot();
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
                this.snapshot = this.core.snapshot();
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
                this.snapshot = this.core.snapshot();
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
                .spawn(async move {
                    let version = db
                        .get_setting("facebook.graph_api_version")?
                        .unwrap_or_else(|| "v26.0".to_string());
                    let client = reqwest::Client::new();
                    let identity =
                        crate::publisher::fetch_page_identity(&client, &version, &token).await?;
                    let envelope = crate::crypto::encrypt_envelope(&token, &master_key)?;
                    db.save_facebook_page(
                        &identity.id,
                        &identity.name,
                        &envelope,
                        niche_id.as_deref(),
                        &version,
                    )?;
                    anyhow::Ok(identity)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.page_task_running = false;
                let note = match result {
                    Ok(Ok(identity)) => format!("Connected Facebook Page \"{}\".", identity.name),
                    Ok(Err(error)) => format!("Could not connect Page: {error:#}"),
                    Err(error) => format!("Page task failed: {error}"),
                };
                this.snapshot = this.core.snapshot();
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
                this.snapshot = this.core.snapshot();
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
            self.status_note = Some("Cloudflare keys need the account ID too.".into());
            cx.notify();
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
                for input in [&self.key_name_input, &self.key_value_input, &self.key_account_input] {
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
                self.refresh_snapshot(cx);
                self.status_note = Some(format!("Saved {} key \"{label}\" (encrypted).", provider.as_str()).into());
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
            .on_click(cx.listener(move |this, _, window, cx| {
                if target == Route::BrandStudio && this.route != target {
                    this.brand_studio
                        .update(cx, |studio, cx| studio.reload(None, window, cx));
                }
                this.route = target;
                cx.notify();
            }))
    }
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
        let entity_approve = entity_handle.clone();
        let entity_reject = entity_handle.clone();
        let entity_select_article = entity_handle.clone();
        let entity_open_article = entity_handle.clone();
        let entity_generate = entity_handle.clone();
        let entity_select_draft = entity_handle.clone();
        let entity_publish = entity_handle.clone();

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
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size_8()
                                    .flex_shrink_0()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().sidebar_primary)
                                    .text_color(cx.theme().sidebar_primary_foreground)
                                    .child(Icon::new(IconName::GalleryVerticalEnd)),
                            )
                            .when(!icon_collapsed, |this| {
                                this.child(
                                    v_flex()
                                        .flex_1()
                                        .overflow_hidden()
                                        .child(div().font_bold().child("Syndicate"))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .child("$0 FB Niche Desk"),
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
                                            .child(div().text_lg().font_bold().child(self.route.title()))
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
                                Route::Overview => views::render_overview(&self.snapshot, cx).into_any_element(),
                                Route::NichesAndFeeds => {
                                    let add_term_entity = cx.entity().downgrade();
                                    let toggle_term_entity = cx.entity().downgrade();
                                    let delete_term_entity = cx.entity().downgrade();
                                    let run_ingestion_entity = cx.entity().downgrade();
                                    views::render_niches_and_feeds(
                                        &self.snapshot,
                                        &self.query_input,
                                        move |_, cx| {
                                            if let Some(view) = add_term_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    let term = this.query_input.read(cx).value().to_string().trim().to_string();
                                                    if term.is_empty() {
                                                        this.status_note = Some("Enter a search term first.".into());
                                                    } else if let Some(niche) = this.snapshot.niches.first() {
                                                        let record = NicheSearchTerm {
                                                            id: 0,
                                                            niche_id: niche.id.clone(),
                                                            term,
                                                            is_active: true,
                                                            poll_interval_minutes: 30,
                                                            created_at: String::new(),
                                                            updated_at: String::new(),
                                                        };
                                                        match this.core.db.save_search_term(&record) {
                                                            Ok(_) => this.status_note = Some("Google News search term saved.".into()),
                                                            Err(error) => this.status_note = Some(format!("Could not save search term: {error}").into()),
                                                        }
                                                        this.refresh_snapshot(cx);
                                                    } else {
                                                        this.status_note = Some("Create a niche before adding search terms.".into());
                                                    }
                                                    cx.notify();
                                                });
                                            }
                                        },
                                        move |term_id, active, _, cx| {
                                            if let Some(view) = toggle_term_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    match this.core.db.set_search_term_active(term_id, active) {
                                                        Ok(true) => this.status_note = Some(if active { "Search term resumed." } else { "Search term paused." }.into()),
                                                        Ok(false) => this.status_note = Some("Search term was not found.".into()),
                                                        Err(error) => this.status_note = Some(format!("Could not update search term: {error}").into()),
                                                    }
                                                    this.refresh_snapshot(cx);
                                                });
                                            }
                                        },
                                        move |term_id, _, cx| {
                                            if let Some(view) = delete_term_entity.upgrade() {
                                                view.update(cx, |this, cx| {
                                                    match this.core.db.delete_search_term(term_id) {
                                                        Ok(true) => this.status_note = Some("Search term removed.".into()),
                                                        Ok(false) => this.status_note = Some("Search term was not found.".into()),
                                                        Err(error) => this.status_note = Some(format!("Could not remove search term: {error}").into()),
                                                    }
                                                    this.refresh_snapshot(cx);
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
                                                view.update(cx, |this, cx| {
                                                    this.selected_article_id = Some(article_id);
                                                    cx.notify();
                                                });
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
                                                cx.notify();
                                            });
                                        }
                                    },
                                    move |id, _, cx| {
                                        if let Some(view) = entity_approve.upgrade() {
                                            view.update(cx, |this, cx| {
                                                let _ = this.core.db.update_draft_status(
                                                    id,
                                                    DraftStatus::Approved,
                                                    None,
                                                );
                                                this.refresh_snapshot(cx);
                                            });
                                        }
                                    },
                                    move |id, _, cx| {
                                        if let Some(view) = entity_reject.upgrade() {
                                            view.update(cx, |this, cx| {
                                                let _ = this.core.db.update_draft_status(
                                                    id,
                                                    DraftStatus::Rejected,
                                                    Some("Rejected in Review Gate"),
                                                );
                                                this.refresh_snapshot(cx);
                                            });
                                        }
                                    },
                                    self.publishing_draft,
                                    move |id, _, cx| {
                                        if let Some(view) = entity_publish.upgrade() {
                                            view.update(cx, |this, cx| this.start_publish(id, cx));
                                        }
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                Route::BrandStudio => self.brand_studio.clone().into_any_element(),
                                Route::AiProviders => {
                                    let pick_entity = cx.entity().downgrade();
                                    let save_entity = cx.entity().downgrade();
                                    let toggle_entity = cx.entity().downgrade();
                                    let delete_entity = cx.entity().downgrade();
                                    views::render_ai_providers(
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
                                    )
                                    .into_any_element()
                                }
                                Route::FacebookSettings => {
                                    let connect_entity = cx.entity().downgrade();
                                    let check_entity = cx.entity().downgrade();
                                    let remove_entity = cx.entity().downgrade();
                                    let automation_entity = cx.entity().downgrade();
                                    views::render_facebook_settings(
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
                                    )
                                    .into_any_element()
                                }
                            }),
                    ),
            )
    }
}
