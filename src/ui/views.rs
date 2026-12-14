//! Reusable UI panels and views for Syndicate's six workstations.

use gpui_kit::base::{Disableable, Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppSnapshot;
use crate::domain::{DraftStatus, LlmProvider, NicheDraft};
use crate::ingestion::{GoogleNewsModifiers, GoogleNewsOptions, build_google_news_url};

/// Shared metric tile used across Overview and sub-dashboards.
pub fn stat_card(
    id: &'static str,
    title: &'static str,
    value: String,
    hint: &'static str,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .id(id)
        .flex_1()
        .min_w(px(160.))
        .p_4()
        .gap_1()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(title),
        )
        .child(div().text_2xl().font_bold().child(value))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(hint),
        )
}

/// Shared bordered container panel.
pub fn section_panel(title: &'static str, cx: &App) -> Div {
    v_flex()
        .p_4()
        .gap_3()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .child(div().text_sm().font_bold().child(title))
}

pub fn render_overview(snapshot: &AppSnapshot, cx: &App) -> impl IntoElement {
    let m = &snapshot.metrics;
    v_flex()
        .gap_4()
        .child(
            h_flex()
                .gap_3()
                .child(stat_card(
                    "kpi-niches",
                    "Active Niches",
                    m.active_niches.to_string(),
                    "Topic channels configured",
                    cx,
                ))
                .child(stat_card(
                    "kpi-sources",
                    "Ingestion Feeds",
                    m.active_sources.to_string(),
                    "Google News & RSS streams",
                    cx,
                ))
                .child(stat_card(
                    "kpi-review",
                    "Pending Review",
                    m.drafts_pending_review.to_string(),
                    "Drafts waiting in Review Gate",
                    cx,
                ))
                .child(stat_card(
                    "kpi-published",
                    "Published to FB",
                    m.drafts_published.to_string(),
                    "Delivered at $0 cloud cost",
                    cx,
                )),
        )
        .child(
            section_panel("Zero-Cost Local Stack Status", cx)
                .child(Label::new("• Database: Local SQLite (WAL mode) — $0/month"))
                .child(Label::new("• Media & Cards: Local disk + direct Facebook binary multipart upload — $0/month"))
                .child(Label::new("• Scraper / WAF / Renderer: Direct reqwest + local headless Edge/Chrome — $0/month"))
                .child(Label::new("• AI Inference: Local Ollama + rotated free-tier Groq / Gemini / Cloudflare keys — $0/month")),
        )
        .child(
            section_panel("Active Niche Channels", cx).children(
                snapshot.niches.iter().enumerate().map(|(ix, niche)| {
                    h_flex()
                        .id(("overview-niche", ix))
                        .justify_between()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .gap_1()
                                .child(div().font_semibold().child(niche.name.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!(
                                            "lang: {} • tone: {} • hashtags: {}",
                                            niche.target_language,
                                            niche.tone_style,
                                            niche.default_hashtags.join(" ")
                                        )),
                                ),
                        )
                        .child(Icon::new(IconName::CircleCheck).text_color(cx.theme().primary))
                }),
            ),
        )
}

pub fn render_niches_and_feeds(
    snapshot: &AppSnapshot,
    query_input: &Entity<InputState>,
    on_add_search_term: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_toggle_search_term: impl Fn(i64, bool, &mut Window, &mut App) + Clone + 'static,
    on_delete_search_term: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    on_run_ingestion: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_select_article: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    on_open_article: impl Fn(String, &mut Window, &mut App) + Clone + 'static,
    selected_article_id: Option<i64>,
    ingestion_running: bool,
    cx: &App,
) -> impl IntoElement {
    let preview_query = query_input.read(cx).value().to_string();
    let preview_niche = snapshot.niches.first();
    let built_url = if preview_query.trim().is_empty() {
        "Type a search term above to preview its Google News RSS URL...".to_string()
    } else {
        build_google_news_url(&GoogleNewsOptions {
            query: preview_query,
            language: Some(
                preview_niche
                    .map(|n| n.target_language.as_str())
                    .unwrap_or("en")
                    .to_string(),
            ),
            country: Some(
                preview_niche
                    .map(|n| n.target_country.as_str())
                    .unwrap_or("BD")
                    .to_string(),
            ),
            edition: None,
            modifiers: GoogleNewsModifiers::default(),
        })
        .url
    };

    let run_ingestion = on_run_ingestion.clone();
    v_flex()
        .gap_4()
        .child(
            section_panel("Ingestion", cx)
                .child(Label::new("Fetch active Google News search streams and optional RSS/Atom feeds, resolve article URLs, extract content, and save new articles locally."))
                .child(Button::new("run-ingestion-once")
                    .primary()
                    .label(if ingestion_running { "Ingestion Running..." } else { "Run Ingestion Now" })
                    .on_click(move |_, window, cx| run_ingestion(window, cx))),
        )
        .child(
            section_panel("Declarative Google News Query Preview", cx)
                .child(Input::new(query_input))
                .child(Button::new("add-google-news-search-term")
                    .primary()
                    .label("Add as Google News Search Term")
                    .on_click({ let callback = on_add_search_term.clone(); move |_, window, cx| callback(window, cx) }))
                .child(
                    div()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().background)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(built_url),
                ),
        )
        .child(
            section_panel("Niche Google News Search Terms", cx)
                .child(Label::new("Each active term is its own Google News RSS stream. Locale is inherited from its niche; direct RSS/Atom feeds remain optional."))
                .children(snapshot.search_terms.iter().map(|term| {
                    let niche = snapshot.niches.iter().find(|n| n.id == term.niche_id);
                    let niche_name = niche.map(|n| n.name.as_str()).unwrap_or("Unknown niche");
                    let generated_url = niche.map(|n| crate::ingestion::build_niche_search_url(n, term)).unwrap_or_default();
                    let term_id = term.id;
                    let is_active = term.is_active;
                    let toggle = on_toggle_search_term.clone();
                    let remove = on_delete_search_term.clone();
                    h_flex()
                        .gap_2()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(v_flex().flex_1().gap_1()
                            .child(div().font_semibold().child(term.term.clone()))
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(format!("{} • {} • every {}m", niche_name, if is_active { "Active" } else { "Paused" }, term.poll_interval_minutes)))
                            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(generated_url)))
                        .child(v_flex().gap_1()
                            .child(Button::new(("toggle-search-term", term_id as usize)).small()
                                .label(if is_active { "Pause" } else { "Resume" })
                                .on_click(move |_, window, cx| toggle(term_id, !is_active, window, cx)))
                            .child(Button::new(("delete-search-term", term_id as usize)).small()
                                .label("Remove")
                                .on_click(move |_, window, cx| remove(term_id, window, cx))))
                }))
                .when(snapshot.search_terms.is_empty(), |this| this.child(Label::new("No search terms configured yet. Add a term to create a Google News RSS stream."))),
        )
        .child(
            section_panel("Article Library", cx)
                .child(Label::new(format!(
                    "{} saved articles • all saved records loaded • select an article to read its full extracted text",
                    snapshot.articles.len()
                )))
                .when_some(
                    selected_article_id.and_then(|id| snapshot.articles.iter().find(|a| a.id == id)),
                    |panel, article| {
                        let source_url = article.url.clone();
                        let open_source = on_open_article.clone();
                        panel.child(
                            v_flex()
                                .gap_2()
                                .p_3()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().primary)
                                .bg(cx.theme().background)
                                .child(div().font_bold().text_lg().child(article.title.clone()))
                                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(format!(
                                    "{} • {} • {}",
                                    article.source_name,
                                    article.status,
                                    article.published_at.as_deref().unwrap_or("date unavailable")
                                )))
                                .child(div().text_sm().child(article.full_content.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
                                    article.content_preview.clone().unwrap_or_else(|| "No article text was extracted. Open the source to read the original.".to_string())
                                })))
                                .child(Button::new(("open-selected-article-source", article.id as usize))
                                    .small()
                                    .label("Open Original Source")
                                    .on_click(move |_, window, cx| open_source(source_url.clone(), window, cx)))
                        )
                    },
                )
                .children(snapshot.articles.iter().map(|article| {
                    let title = if article.title.trim().is_empty() { "Untitled article" } else { article.title.as_str() };
                    let article_id = article.id;
                    let select_article = on_select_article.clone();
                    let open_source = on_open_article.clone();
                    let source_url = article.url.clone();
                    let selected = selected_article_id == Some(article.id);
                    v_flex().gap_1().p_3().rounded(cx.theme().radius)
                        .border_1().border_color(if selected { cx.theme().primary } else { cx.theme().border })
                        .bg(if selected { cx.theme().background } else { cx.theme().group_box })
                        .child(div().font_semibold().child(title.to_string()))
                        .child(div().text_xs().text_color(cx.theme().muted_foreground)
                            .child(format!("{} • {} • {}", article.source_name, article.status, article.published_at.as_deref().unwrap_or("date unavailable"))))
                        .when_some(article.content_preview.clone(), |this, preview| this.child(
                            div().text_sm().text_color(cx.theme().muted_foreground).child(preview)
                        ))
                        .child(h_flex().gap_2()
                            .child(Button::new(("read-article", article_id as usize))
                                .small()
                                .label(if selected { "Currently Open" } else { "Read Article" })
                                .on_click(move |_, window, cx| select_article(article_id, window, cx)))
                            .child(Button::new(("open-article-source", article_id as usize))
                                .small()
                                .label("Open Source")
                                .on_click(move |_, window, cx| open_source(source_url.clone(), window, cx))))
                }))
                .when(snapshot.articles.is_empty(), |this| this.child(Label::new("No articles discovered yet. Run ingestion to retrieve articles from active feeds."))),
        )
        .child(
            section_panel("Configured Ingestion Sources", cx).children(
                snapshot.sources.iter().enumerate().map(|(ix, src)| {
                    h_flex()
                        .id(("src-row", ix))
                        .justify_between()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .gap_1()
                                .child(div().font_semibold().child(src.name.clone()))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(src.feed_url.clone().unwrap_or_default()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} • every {}m", src.source_type, src.poll_interval_minutes)),
                        )
                }),
            ),
        )
}

#[allow(clippy::too_many_arguments)]
pub fn render_review_gate(
    snapshot: &AppSnapshot,
    selected_draft_id: Option<i64>,
    drafting_running: bool,
    on_generate: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_select: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    on_approve: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    on_reject: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    publishing_draft: Option<i64>,
    on_publish: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let selected: Option<&NicheDraft> = selected_draft_id
        .and_then(|id| snapshot.drafts.iter().find(|d| d.id == id))
        .or_else(|| snapshot.drafts.first());

    h_flex()
        .gap_4()
        .flex_1()
        .min_h_0()
        .child(
            v_flex()
                .w(px(320.))
                .gap_2()
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().group_box)
                .child(div().font_bold().text_sm().child(format!(
                    "Review Queue ({})",
                    snapshot.drafts.len()
                )))
                .child({
                    let generate = on_generate.clone();
                    Button::new("generate-drafts")
                        .small()
                        .primary()
                        .icon(IconName::Bot)
                        .label(if drafting_running { "Generating Drafts..." } else { "Generate Drafts" })
                        .disabled(drafting_running)
                        .on_click(move |_, window, cx| generate(window, cx))
                })
                .when(snapshot.drafts.is_empty(), |this| {
                    this.child(
                        div()
                            .p_4()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("No pending drafts yet. Run ingestion in Niches & Feeds, then Generate Drafts to rewrite new articles with local Ollama or your free-tier keys."),
                    )
                })
                .children(snapshot.drafts.iter().map(|draft| {
                    let draft_id = draft.id;
                    let is_selected = selected.is_some_and(|s| s.id == draft_id);
                    let select_cb = on_select.clone();
                    Button::new(("draft-item", draft_id as usize))
                        .small()
                        .selected(is_selected)
                        .label(match draft.status {
                            DraftStatus::Drafted => draft.headline.clone(),
                            other => format!("[{}] {}", status_badge(other), draft.headline),
                        })
                        .on_click(move |_, window, cx| select_cb(draft_id, window, cx))
                })),
        )
        .child(
            v_flex()
                .flex_1()
                .p_4()
                .gap_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().group_box)
                .map(|this| match selected {
                    Some(draft) => {
                        let id = draft.id;
                        let approve_cb = on_approve.clone();
                        let reject_cb = on_reject.clone();
                        let publish_cb = on_publish.clone();
                        let status = draft.status;
                        let busy = publishing_draft.is_some();
                        this.child(div().text_lg().font_bold().child(draft.headline.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(
                                        "{} • {} • {} • {}",
                                        status_badge(draft.status),
                                        draft.niche_name,
                                        draft.source_name,
                                        draft.post_mode.as_str()
                                    )),
                            )
                            .when_some(draft.last_error.clone(), |this, error| {
                                this.child(
                                    div()
                                        .p_2()
                                        .rounded(cx.theme().radius)
                                        .border_1()
                                        .border_color(cx.theme().danger)
                                        .text_xs()
                                        .child(format!("Last publishing error: {error}")),
                                )
                            })
                            .when_some(draft.social_hook.clone(), |this, hook| {
                                this.child(div().font_semibold().child(hook))
                            })
                            .child(
                                div()
                                    .p_3()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .child(draft.body.clone()),
                            )
                            .when(!draft.other_sources.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!(
                                            "Also reported by: {}",
                                            draft
                                                .other_sources
                                                .iter()
                                                .map(|s| s.name.as_str())
                                                .collect::<Vec<_>>()
                                                .join(", ")
                                        )),
                                )
                            })
                            .when_some(draft.engagement_question.clone(), |this, question| {
                                this.child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("Question: {question}")),
                                )
                            })
                            .when(!draft.hashtags.is_empty(), |this| {
                                this.child(div().text_xs().child(
                                    draft
                                        .hashtags
                                        .iter()
                                        .map(|t| format!("#{t}"))
                                        .collect::<Vec<_>>()
                                        .join(" "),
                                ))
                            })
                            .child(
                                h_flex()
                                    .gap_2()
                                    .when(matches!(status, DraftStatus::Drafted | DraftStatus::DeadLetter), |row| {
                                        row.child(
                                            Button::new("approve-draft")
                                                .primary()
                                                .icon(IconName::Check)
                                                .label(if status == DraftStatus::DeadLetter { "Re-approve" } else { "Approve for Facebook" })
                                                .on_click(move |_, window, cx| approve_cb(id, window, cx)),
                                        )
                                    })
                                    .when(matches!(status, DraftStatus::Approved | DraftStatus::Publishing), |row| {
                                        row.child(
                                            Button::new("publish-draft")
                                                .primary()
                                                .icon(IconName::Globe)
                                                .label(if publishing_draft == Some(id) || status == DraftStatus::Publishing {
                                                    "Publishing..."
                                                } else {
                                                    "Publish to Facebook Page"
                                                })
                                                .disabled(busy || status == DraftStatus::Publishing)
                                                .on_click(move |_, window, cx| publish_cb(id, window, cx)),
                                        )
                                    })
                                    .when(status != DraftStatus::Publishing, |row| {
                                        row.child(
                                            Button::new("reject-draft")
                                                .danger()
                                                .icon(IconName::CircleX)
                                                .label("Reject")
                                                .on_click(move |_, window, cx| reject_cb(id, window, cx)),
                                        )
                                    }),
                            )
                    }
                    None => this.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("Select a draft from the queue to inspect caption, visual card preview, and Facebook dispatch controls."),
                    ),
                }),
        )
}

pub fn render_brand_studio(cx: &App) -> impl IntoElement {
    section_panel("3-Grid Social Card Studio (Local Headless Edge/Chrome)", cx)
        .child(Label::new(
            "• Grid 1: Lead/Source/AI image + dark gradient scrim + bold headline",
        ))
        .child(Label::new(
            "• Grid 2: Brand logo + niche mark + publication date bar",
        ))
        .child(Label::new(
            "• Grid 3: Source attribution & Syndicate badge bar",
        ))
        .child(Label::new(
            "• Supported ratios: 1:1 (1080×1080), 4:5 (1080×1350), 16:9 (1280×720)",
        ))
}

/// Inputs for the "Add AI key" form on the AI Providers screen.
pub struct AiKeyForm<'a> {
    pub provider: LlmProvider,
    pub name: &'a Entity<InputState>,
    pub key: &'a Entity<InputState>,
    pub account: &'a Entity<InputState>,
}

fn provider_label(provider: LlmProvider) -> &'static str {
    match provider {
        LlmProvider::Groq => "Groq",
        LlmProvider::Gemini => "Google Gemini",
        LlmProvider::Cloudflare => "Cloudflare Workers AI",
        LlmProvider::Ollama => "Local Ollama",
        LlmProvider::Openai => "OpenAI",
        LlmProvider::Custom => "Custom",
    }
}

pub fn render_ai_providers(
    snapshot: &AppSnapshot,
    form: AiKeyForm<'_>,
    on_pick_provider: impl Fn(LlmProvider, &mut Window, &mut App) + Clone + 'static,
    on_save_key: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_toggle_key: impl Fn(i64, bool, &mut Window, &mut App) + Clone + 'static,
    on_delete_key: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let key_count = |provider: LlmProvider| {
        snapshot
            .ai_keys
            .iter()
            .filter(|k| k.provider == provider && k.is_active)
            .count()
    };

    let chain_panel = section_panel("Drafting Order (free-tier cloud first, local last)", cx)
        .children(snapshot.rewrite_chain.iter().enumerate().map(|(ix, (provider, model))| {
            let readiness = if *provider == LlmProvider::Ollama {
                "last resort, only if installed".to_string()
            } else {
                match key_count(*provider) {
                    0 => "no keys yet, skipped".to_string(),
                    1 => "1 active key".to_string(),
                    n => format!("{n} active keys, rotated"),
                }
            };
            h_flex()
                .gap_2()
                .child(div().font_semibold().child(format!("{}. {}", ix + 1, provider_label(*provider))))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(format!("{model} • {readiness}")))
        }));

    let pick = on_pick_provider.clone();
    let save = on_save_key.clone();
    let add_panel = section_panel("Add Free-Tier API Key", cx)
        .child(
            h_flex().gap_2().children(
                [LlmProvider::Groq, LlmProvider::Gemini, LlmProvider::Cloudflare]
                    .into_iter()
                    .map(|provider| {
                        let pick = pick.clone();
                        Button::new(("pick-provider", provider as usize))
                            .small()
                            .selected(form.provider == provider)
                            .label(provider_label(provider))
                            .on_click(move |_, window, cx| pick(provider, window, cx))
                    }),
            ),
        )
        .child(Input::new(form.name))
        .child(Input::new(form.key))
        .when(form.provider == LlmProvider::Cloudflare, |this| this.child(Input::new(form.account)))
        .child(
            Button::new("save-ai-key")
                .primary()
                .icon(IconName::Plus)
                .label(format!("Save {} Key", provider_label(form.provider)))
                .on_click(move |_, window, cx| save(window, cx)),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("Keys are encrypted with AES-GCM-256 before they touch SQLite. Vault key: {}.", snapshot.master_key_source)),
        );

    let keys_panel = section_panel("Stored Keys", cx)
        .when(snapshot.ai_keys.is_empty(), |this| {
            this.child(Label::new("No keys yet. Add a Groq, Gemini or Cloudflare key above to start drafting."))
        })
        .children(snapshot.ai_keys.iter().map(|key| {
            let id = key.id;
            let active = key.is_active;
            let status = match key.rate_limit_reset_at {
                _ if !active => "paused".to_string(),
                Some(until) if until > now_ms => format!("cooling down {}s", (until - now_ms + 999) / 1000),
                _ => "ready".to_string(),
            };
            let toggle = on_toggle_key.clone();
            let delete = on_delete_key.clone();
            h_flex()
                .id(("ai-key", id as usize))
                .justify_between()
                .items_center()
                .gap_2()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    v_flex()
                        .child(div().font_semibold().child(format!("{} • {}", provider_label(key.provider), key.secret_name)))
                        .child(div().text_xs().text_color(cx.theme().muted_foreground).child(format!(
                            "{}{} • used {} times • {}",
                            key.masked_id,
                            key.account_id.as_deref().map(|a| format!(" • account {a}")).unwrap_or_default(),
                            key.usage_count,
                            status
                        ))),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new(("toggle-ai-key", id as usize))
                                .small()
                                .label(if active { "Pause" } else { "Resume" })
                                .on_click(move |_, window, cx| toggle(id, !active, window, cx)),
                        )
                        .child(
                            Button::new(("delete-ai-key", id as usize))
                                .small()
                                .danger()
                                .icon(IconName::Delete)
                                .label("Remove")
                                .on_click(move |_, window, cx| delete(id, window, cx)),
                        ),
                )
        }));

    v_flex().gap_4().child(chain_panel).child(add_panel).child(keys_panel)
}

#[allow(clippy::too_many_arguments)]
pub fn render_facebook_settings(
    snapshot: &AppSnapshot,
    db_path: String,
    token_input: &Entity<InputState>,
    page_task_running: bool,
    on_connect: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_check: impl Fn(String, &mut Window, &mut App) + Clone + 'static,
    on_remove: impl Fn(String, &mut Window, &mut App) + Clone + 'static,
    on_set_automation: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let connect = on_connect.clone();
    let set_automation = on_set_automation.clone();
    let enabled = snapshot.scheduler_enabled;
    let policy = &snapshot.posting_policy;
    v_flex()
        .gap_4()
        .child(
            section_panel("Connect a Facebook Page", cx)
                .child(Label::new("Paste a Page Access Token. Syndicate asks Facebook which Page it belongs to, then stores it encrypted and assigns it to your niche."))
                .child(Input::new(token_input))
                .child(
                    Button::new("connect-fb-page")
                        .primary()
                        .icon(IconName::Plus)
                        .label(if page_task_running { "Checking..." } else { "Connect Page" })
                        .disabled(page_task_running)
                        .on_click(move |_, window, cx| connect(window, cx)),
                ),
        )
        .child(
            section_panel("Connected Facebook Pages", cx)
                .when(snapshot.pages.is_empty(), |this| {
                    this.child(Label::new("No Facebook Pages connected yet."))
                })
                .children(snapshot.pages.iter().enumerate().map(|(ix, page)| {
                    let check = on_check.clone();
                    let remove = on_remove.clone();
                    let check_id = page.id.clone();
                    let remove_id = page.id.clone();
                    let niche = page
                        .niche_id
                        .as_deref()
                        .and_then(|id| snapshot.niches.iter().find(|n| n.id == id))
                        .map(|n| n.name.as_str())
                        .unwrap_or("no niche");
                    h_flex()
                        .id(("fb-page", ix))
                        .justify_between()
                        .items_center()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .child(div().font_semibold().child(page.page_name.clone()))
                                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(format!(
                                    "Page {} • {} • {} • token {}",
                                    page.page_id, niche, page.graph_api_version, page.validation_status
                                ))),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new(("check-fb-page", ix))
                                        .small()
                                        .label("Check Token")
                                        .disabled(page_task_running)
                                        .on_click(move |_, window, cx| check(check_id.clone(), window, cx)),
                                )
                                .child(
                                    Button::new(("remove-fb-page", ix))
                                        .small()
                                        .danger()
                                        .icon(IconName::Delete)
                                        .label("Disconnect")
                                        .on_click(move |_, window, cx| remove(remove_id.clone(), window, cx)),
                                ),
                        )
                })),
        )
        .child(
            section_panel("Automation", cx)
                .child(Label::new(format!(
                    "When on: every {} minutes Syndicate fetches feeds, adds new outlets to live posts and drafts new articles. Approved drafts are posted one at a time between {:02}:00 and {:02}:00, at least {} minutes apart, up to {} a day. Nothing is posted without your approval.",
                    snapshot.poll_interval_minutes,
                    policy.window_start_hour,
                    policy.window_end_hour,
                    policy.min_gap_minutes,
                    policy.max_posts_per_day
                )))
                .child(
                    Button::new("toggle-automation")
                        .when(!enabled, |b| b.primary())
                        .label(if enabled { "Turn Automation Off" } else { "Turn Automation On" })
                        .on_click(move |_, window, cx| set_automation(!enabled, window, cx)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(match &snapshot.scheduler_summary {
                            Some(summary) => format!("Last automatic run: {summary}"),
                            None => "No automatic run yet.".to_string(),
                        }),
                ),
        )
        .child(
            section_panel("Local Runtime Paths", cx)
                .child(Label::new(format!("SQLite Database: {db_path}")))
                .child(Label::new("Graph API Policy: Targets Facebook Pages via /{page_id}/photos and /{page_id}/feed (Meta deprecated Groups API in v19+).")),
        )
}

fn status_badge(status: DraftStatus) -> &'static str {
    match status {
        DraftStatus::New | DraftStatus::Drafted => "Needs review",
        DraftStatus::Approved => "Approved",
        DraftStatus::Publishing => "Publishing",
        DraftStatus::Published => "Published",
        DraftStatus::Rejected => "Rejected",
        DraftStatus::DeadLetter => "Failed",
    }
}
