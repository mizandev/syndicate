//! Reusable UI panels and views for Syndicate's six workstations.

use gpui_kit::base::{Disableable, Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppSnapshot, Route};
use crate::domain::{CanonicalArticle, DraftStatus, LlmProvider};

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
        .child(crate::ui::fonts::display_text(&value).text_3xl())
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(hint),
        )
}

/// Small secondary text used for descriptions inside panels.
pub fn note_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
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
        .child(crate::ui::fonts::display_text(title).text_base())
}

/// Overview quick actions; each carries what to do when clicked.
pub struct OverviewActions<N, S, W> {
    pub navigate: N,
    pub search: S,
    pub write: W,
    pub searching: bool,
    pub writing: bool,
}

pub fn render_overview<N, S, W>(
    snapshot: &AppSnapshot,
    actions: OverviewActions<N, S, W>,
    cx: &App,
) -> impl IntoElement
where
    N: Fn(Route, &mut Window, &mut App) + Clone + 'static,
    S: Fn(&mut Window, &mut App) + Clone + 'static,
    W: Fn(&mut Window, &mut App) + Clone + 'static,
{
    let m = &snapshot.metrics;
    let policy = &snapshot.posting_policy;
    let terms_for = |niche_id: &str| {
        snapshot
            .search_terms
            .iter()
            .filter(|t| t.niche_id == niche_id && t.is_active)
            .count()
    };
    let has_terms = snapshot
        .niches
        .iter()
        .any(|n| n.is_active && terms_for(&n.id) > 0);

    // (done, title, how, where to go)
    let steps: [(bool, &str, &str, Route); 5] = [
        (
            m.active_ai_keys > 0,
            "Add a free AI key",
            "Groq, Gemini or Cloudflare. Drafts are written with these.",
            Route::AiProviders,
        ),
        (
            has_terms,
            "Set up a niche and its search terms",
            "Pick languages and what to search Google News for.",
            Route::NichesAndFeeds,
        ),
        (
            m.connected_pages > 0,
            "Connect a Facebook Page",
            "Paste a Page access token. It is stored encrypted.",
            Route::FacebookSettings,
        ),
        (
            m.canonical_items > 0,
            "Find your first stories",
            "Click Search Now below, or wait for automation.",
            Route::NichesAndFeeds,
        ),
        (
            snapshot.scheduler_enabled,
            "Turn on automation",
            "Searches, drafts and posts approved drafts on a schedule.",
            Route::FacebookSettings,
        ),
    ];
    let remaining = steps.iter().filter(|s| !s.0).count();

    let navigate = actions.navigate.clone();
    let to_review = actions.navigate.clone();
    let search = actions.search.clone();
    let write = actions.write.clone();

    v_flex()
        .gap_4()
        .child(
            h_flex()
                .gap_3()
                .child(stat_card(
                    "kpi-review",
                    "Waiting for review",
                    m.drafts_pending_review.to_string(),
                    "Drafts to approve or reject",
                    cx,
                ))
                .child(stat_card(
                    "kpi-approved",
                    "Approved",
                    m.drafts_approved.to_string(),
                    "Queued for the next posting slot",
                    cx,
                ))
                .child(stat_card(
                    "kpi-today",
                    "Posted today",
                    format!("{} / {}", snapshot.posts_today, policy.max_posts_per_day),
                    "Automatic posts against the daily cap",
                    cx,
                ))
                .child(stat_card(
                    "kpi-failed",
                    "Failed",
                    m.drafts_failed.to_string(),
                    "Gave up after 3 tries; see Review Gate",
                    cx,
                )),
        )
        .when(remaining > 0, |this| {
            this.child(
                section_panel("Get Set Up", cx)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{} of {} steps left.", remaining, steps.len())),
                    )
                    .children(steps.into_iter().enumerate().map(|(ix, (done, title, how, route))| {
                        let go = navigate.clone();
                        h_flex()
                            .gap_3()
                            .items_center()
                            .child(if done {
                                Icon::new(IconName::CircleCheck)
                                    .text_color(cx.theme().success)
                                    .into_any_element()
                            } else {
                                div()
                                    .size_4()
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .border_2()
                                    .border_color(cx.theme().muted_foreground)
                                    .into_any_element()
                            })
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .when(done, |d| d.text_color(cx.theme().muted_foreground))
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(how),
                                    ),
                            )
                            .when(!done, |row| {
                                row.child(
                                    Button::new(("setup-go", ix))
                                        .xsmall()
                                        .label("Open")
                                        .icon(IconName::ArrowRight)
                                        .on_click(move |_, window, cx| go(route, window, cx)),
                                )
                            })
                    })),
            )
        })
        .child(
            section_panel("Today", cx)
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("overview-search")
                                .small()
                                .icon(IconName::RefreshCw)
                                .label(if actions.searching { "Searching..." } else { "Search Now" })
                                .disabled(actions.searching)
                                .on_click(move |_, window, cx| search(window, cx)),
                        )
                        .child(
                            Button::new("overview-write")
                                .small()
                                .icon(IconName::Bot)
                                .label(if actions.writing { "Writing..." } else { "Write Drafts" })
                                .disabled(actions.writing || m.active_ai_keys == 0)
                                .on_click(move |_, window, cx| write(window, cx)),
                        )
                        .child(
                            Button::new("overview-review")
                                .small()
                                .primary()
                                .icon(IconName::Inbox)
                                .label(match m.drafts_pending_review {
                                    0 => "Open Review Gate".to_string(),
                                    1 => "Review 1 Draft".to_string(),
                                    n => format!("Review {n} Drafts"),
                                })
                                .on_click(move |_, window, cx| to_review(Route::ReviewGate, window, cx)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(if snapshot.scheduler_enabled {
                            format!(
                                "Automation is on: searching every {} minutes, posting between {:02}:00 and {:02}:00, at least {} minutes apart.",
                                snapshot.poll_interval_minutes,
                                policy.window_start_hour,
                                policy.window_end_hour,
                                policy.min_gap_minutes
                            )
                        } else {
                            "Automation is off. Nothing is searched or posted unless you click.".to_string()
                        }),
                )
                .when_some(snapshot.scheduler_summary.clone(), |this, summary| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Last automatic run: {summary}")),
                    )
                }),
        )
        .child(
            section_panel("Niches", cx)
                .when(snapshot.niches.is_empty(), |this| {
                    this.child(note_text("No niches yet. Create one in Niches & Feeds.", cx))
                })
                .children(snapshot.niches.iter().enumerate().map(|(ix, niche)| {
                    let page = snapshot
                        .pages
                        .iter()
                        .find(|p| p.niche_id.as_deref() == Some(niche.id.as_str()) && p.is_active)
                        .map(|p| p.page_name.clone());
                    let others = crate::ingestion::other_search_languages(niche)
                        .iter()
                        .map(|c| crate::i18n::language_name(c))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let searches = if others.is_empty() {
                        "each term's own language".to_string()
                    } else {
                        format!("each term's own language + {others}")
                    };
                    h_flex()
                        .id(("overview-niche", ix))
                        .gap_3()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_0p5()
                                .child(div().font_semibold().child(if niche.is_active {
                                    niche.name.clone()
                                } else {
                                    format!("{} (paused)", niche.name)
                                }))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!(
                                            "Posts in {} • searches in {} • {}",
                                            crate::i18n::language_name(&niche.target_language),
                                            searches,
                                            match terms_for(&niche.id) {
                                                1 => "1 search term".to_string(),
                                                n => format!("{n} search terms"),
                                            }
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if page.is_some() {
                                    cx.theme().foreground
                                } else {
                                    cx.theme().muted_foreground
                                })
                                .child(page.unwrap_or_else(|| "No Page connected".to_string())),
                        )
                })),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Runs entirely on this PC: local database, local card rendering with Edge or Chrome, free-tier AI. No monthly cost."),
        )
}

/// Articles shown per page in the library.
pub const ARTICLES_PER_PAGE: usize = 25;

#[allow(clippy::too_many_arguments)]
/// Articles matching the library search, the page shown, and the page count.
pub fn visible_articles<'a>(
    snapshot: &'a AppSnapshot,
    query: &str,
    page: usize,
) -> (Vec<&'a CanonicalArticle>, usize, usize, usize) {
    let query = query.trim().to_lowercase();
    let matching: Vec<&CanonicalArticle> = snapshot
        .articles
        .iter()
        .filter(|a| {
            query.is_empty()
                || a.title.to_lowercase().contains(&query)
                || a.source_name.to_lowercase().contains(&query)
        })
        .collect();
    let pages = matching.len().div_ceil(ARTICLES_PER_PAGE).max(1);
    let page = page.min(pages - 1);
    let total = matching.len();
    let visible = matching
        .into_iter()
        .skip(page * ARTICLES_PER_PAGE)
        .take(ARTICLES_PER_PAGE)
        .collect();
    (visible, total, page, pages)
}

/// True when a saved article has only its headline or was saved as one block of text
/// (by the older reader), so opening it should read the page again.
pub fn article_needs_reread(article: &CanonicalArticle) -> bool {
    let text = article.full_content.as_deref().unwrap_or("").trim();
    // The older reader never kept paragraph breaks, and sometimes kept only a teaser.
    !article.url.is_empty() && !text.contains("\n\n")
}

/// "14 Dec 2026, 1:05 PM" in the PC's time zone.
pub fn friendly_date(value: Option<&str>) -> String {
    let Some(raw) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return "date unknown".to_string();
    };
    let format = "%-d %b %Y, %-I:%M %p";
    if let Ok(when) = chrono::DateTime::parse_from_rfc3339(raw) {
        return when
            .with_timezone(&chrono::Local)
            .format(format)
            .to_string();
    }
    if let Ok(when) = chrono::DateTime::parse_from_rfc2822(raw) {
        return when
            .with_timezone(&chrono::Local)
            .format(format)
            .to_string();
    }
    // Older entries kept the publisher's own wording or local time without a zone.
    match crate::ingestion::dates::parse(raw) {
        Some(crate::ingestion::dates::Parsed::Zoned(when)) => when
            .with_timezone(&chrono::Local)
            .format(format)
            .to_string(),
        Some(crate::ingestion::dates::Parsed::Local(naive)) => naive.format(format).to_string(),
        None => raw.to_string(),
    }
}

/// Article text with its light markup drawn: "## " subheadings, "• " list items, "> "
/// quotes, blank lines between paragraphs and line breaks inside them.
pub fn article_body(text: &str, cx: &App) -> Div {
    v_flex().gap_3().children(
        text.split("\n\n")
            .map(str::trim)
            .filter(|b| !b.is_empty())
            .map(|block| {
                if let Some(heading) = block.strip_prefix("## ") {
                    crate::ui::fonts::content_text(heading.to_string(), cx)
                        .font_bold()
                        .text_base()
                        .pt_1()
                } else if let Some(item) = block.strip_prefix("• ") {
                    h_flex()
                        .gap_2()
                        .items_start()
                        .pl_2()
                        .child(div().child("•"))
                        .child(
                            crate::ui::fonts::content_text(item.to_string(), cx)
                                .flex_1()
                                .min_w_0(),
                        )
                } else if let Some(quote) = block.strip_prefix("> ") {
                    crate::ui::fonts::content_text(quote.to_string(), cx)
                        .pl_3()
                        .border_l_2()
                        .border_color(cx.theme().primary)
                        .italic()
                        .text_color(cx.theme().muted_foreground)
                } else {
                    crate::ui::fonts::content_text(block.to_string(), cx)
                }
            }),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_niches_and_feeds(
    snapshot: &AppSnapshot,
    niche_editor: AnyElement,
    article_query: &Entity<InputState>,
    article_page: usize,
    on_page: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    on_run_ingestion: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_select_article: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    on_open_article: impl Fn(String, &mut Window, &mut App) + Clone + 'static,
    on_reread_article: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    article_images: &std::collections::HashMap<String, crate::media::cache::CachedImage>,
    rereading_article: Option<i64>,
    selected_article_id: Option<i64>,
    ingestion_running: bool,
    cx: &App,
) -> impl IntoElement {
    let query = article_query.read(cx).value().to_string();
    let (visible, matching_len, page, pages) = visible_articles(snapshot, &query, article_page);
    let prev = on_page.clone();
    let next = on_page.clone();

    let run_ingestion = on_run_ingestion.clone();
    v_flex()
        .gap_4()
        .child(
            section_panel("Find Stories", cx)
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Searches Google News for every active term in the language it is written in (and its translations, for niches that search other languages), plus any RSS feeds, then saves new articles locally. The scheduler also does this automatically."),
                        )
                        .child(div().flex_shrink_0().child(
                            Button::new("run-ingestion-once")
                                .primary()
                                .small()
                                .icon(IconName::RefreshCw)
                                .label(if ingestion_running { "Searching..." } else { "Search Now" })
                                .disabled(ingestion_running)
                                .on_click(move |_, window, cx| run_ingestion(window, cx)),
                        )),
                ),
        )
        .child(niche_editor)
        .child(
            section_panel("Article Library", cx)
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().w(px(320.)).child(Input::new(article_query).small()))
                        .child(div().flex_1().text_xs().text_color(cx.theme().muted_foreground).child(format!(
                            "{} of {} articles • page {} of {}",
                            matching_len,
                            snapshot.articles.len(),
                            page + 1,
                            pages
                        )))
                        .child(
                            Button::new("articles-prev")
                                .xsmall()
                                .icon(IconName::ChevronLeft)
                                .disabled(page == 0)
                                .on_click(move |_, window, cx| prev(page.saturating_sub(1), window, cx)),
                        )
                        .child(
                            Button::new("articles-next")
                                .xsmall()
                                .icon(IconName::ChevronRight)
                                .disabled(page + 1 >= pages)
                                .on_click(move |_, window, cx| next(page + 1, window, cx)),
                        ),
                )
                .children(visible.into_iter().map(|article| {
                    let title = if article.title.trim().is_empty() { "Untitled article" } else { article.title.as_str() };
                    let article_id = article.id;
                    let selected = selected_article_id == Some(article.id);
                    let image = article
                        .image_url
                        .as_ref()
                        .filter(|u| !crate::extraction::images::is_noise(u))
                        .and_then(|u| article_images.get(u))
                        .cloned();
                    let toggle = on_select_article.clone();
                    let toggle_button = on_select_article.clone();
                    let open_source = on_open_article.clone();
                    let reread = on_reread_article.clone();
                    let source_url = article.url.clone();
                    let rereading = rereading_article == Some(article_id);
                    let headline_only = article.full_content.as_deref().unwrap_or("").trim().chars().count() < 200;
                    let meta = format!(
                        "{} • {} • {}",
                        article.source_name,
                        friendly_date(article.published_at.as_deref()),
                        article.status
                    );

                    // The whole top of the card opens and closes the article.
                    let header = h_flex()
                        .id(("article-card", article_id as usize))
                        .gap_3()
                        .items_start()
                        .cursor_pointer()
                        .on_click(move |_, window, cx| toggle(article_id, window, cx))
                        .when_some(image.clone().filter(|_| !selected), |this, photo| {
                            this.child(
                                img(photo.path)
                                    .flex_none()
                                    .w(px(132.))
                                    .h(px(84.))
                                    .rounded(cx.theme().radius)
                                    .object_fit(ObjectFit::Cover),
                            )
                        })
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(
                                    crate::ui::fonts::content_text(title.to_string(), cx)
                                        .font_semibold()
                                        .when(selected, |t| t.text_lg().font_bold()),
                                )
                                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(meta))
                                .when(!selected && headline_only, |this| {
                                    this.child(
                                        div()
                                            .text_xs()
                                            .italic()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("Only the headline was saved. Open it to fetch the full story."),
                                    )
                                })
                                .when(!selected && !headline_only, |this| {
                                    this.when_some(article.content_preview.clone(), |this, preview| {
                                        this.child(
                                            crate::ui::fonts::content_text(preview, cx)
                                                .text_sm()
                                                .line_clamp(3)
                                                .text_color(cx.theme().muted_foreground),
                                        )
                                    })
                                }),
                        );

                    let body_text = article
                        .full_content
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| "No article text was saved. Click Read Again or open the source.".to_string());

                    v_flex()
                        .gap_2()
                        .p_3()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(if selected { cx.theme().primary } else { cx.theme().border })
                        .bg(if selected { cx.theme().background } else { cx.theme().group_box })
                        .child(header)
                        .when(selected, |this| {
                            this.when_some(image, |this, photo| {
                                // Sized from the photo's own shape and kept to the left.
                                let height = 340.0_f32.min(720.0 / photo.aspect);
                                this.child(
                                    img(photo.path)
                                        .w(px(height * photo.aspect))
                                        .h(px(height))
                                        .max_w_full()
                                        .rounded(cx.theme().radius)
                                        .object_fit(ObjectFit::Cover),
                                )
                            })
                            .when(rereading, |this| {
                                this.child(note_text("Reading the article again with the current reader...", cx))
                            })
                            .child(article_body(&body_text, cx).text_sm().pt_1())
                        })
                        .child(
                            h_flex()
                                .gap_2()
                                .pt_1()
                                .child(
                                    Button::new(("read-article", article_id as usize))
                                        .small()
                                        .when(selected, |b| b.selected(true))
                                        .label(if selected { "Close Article" } else { "Read Article" })
                                        .on_click(move |_, window, cx| toggle_button(article_id, window, cx)),
                                )
                                .child(
                                    Button::new(("open-article-source", article_id as usize))
                                        .small()
                                        .ghost()
                                        .icon(IconName::ExternalLink)
                                        .label("Open Source")
                                        .on_click(move |_, window, cx| open_source(source_url.clone(), window, cx)),
                                )
                                .when(selected, |this| {
                                    this.child(
                                        Button::new(("reread-article", article_id as usize))
                                            .small()
                                            .ghost()
                                            .icon(IconName::RefreshCw)
                                            .label(if rereading { "Reading..." } else { "Read Again" })
                                            .disabled(rereading)
                                            .on_click(move |_, window, cx| reread(article_id, window, cx)),
                                    )
                                }),
                        )
                }))
                .when(snapshot.articles.is_empty(), |this| this.child(note_text("No articles yet. Click Search Now above to find stories.", cx))),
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

pub fn render_review_gate(
    snapshot: &AppSnapshot,
    selected_draft_id: Option<i64>,
    drafting_running: bool,
    on_generate: impl Fn(&mut Window, &mut App) + Clone + 'static,
    on_select: impl Fn(i64, &mut Window, &mut App) + Clone + 'static,
    detail: AnyElement,
    cx: &App,
) -> impl IntoElement {
    let generate = on_generate.clone();
    h_flex()
        .gap_4()
        .items_start()
        .child(
            v_flex()
                .w(px(300.))
                .flex_shrink_0()
                .gap_2()
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().group_box)
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_bold().text_sm().child(format!(
                            "Queue ({})",
                            snapshot.drafts.len()
                        )))
                        .child(
                            Button::new("generate-drafts")
                                .xsmall()
                                .primary()
                                .icon(IconName::Bot)
                                .label(if drafting_running { "Writing..." } else { "Write Drafts" })
                                .disabled(drafting_running)
                                .on_click(move |_, window, cx| generate(window, cx)),
                        ),
                )
                .when(snapshot.drafts.is_empty(), |this| {
                    this.child(
                        div()
                            .py_4()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Nothing to review. Search for stories in Niches & Feeds, then click Write Drafts. Drafts are written with your free-tier AI keys."),
                    )
                })
                .children(snapshot.drafts.iter().map(|draft| {
                    let draft_id = draft.id;
                    let is_selected = selected_draft_id == Some(draft_id);
                    let select_cb = on_select.clone();
                    v_flex()
                        .id(("draft-row", draft_id as usize))
                        .gap_0p5()
                        .px_2()
                        .py_1p5()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .border_1()
                        .border_color(if is_selected { cx.theme().primary } else { cx.theme().border })
                        .bg(if is_selected { cx.theme().background } else { cx.theme().group_box })
                        .hover(|s| s.bg(cx.theme().background))
                        .on_click(move |_, window, cx| select_cb(draft_id, window, cx))
                        .child(
                            crate::ui::fonts::content_text(draft.headline.clone(), cx)
                                .text_sm()
                                .font_semibold()
                                .line_clamp(2),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(match draft.status {
                                    DraftStatus::DeadLetter => cx.theme().danger,
                                    _ => cx.theme().muted_foreground,
                                })
                                .truncate()
                                .child(format!(
                                    "{} • {}",
                                    crate::ui::draft_editor::status_label(draft.status),
                                    draft.source_name
                                )),
                        )
                })),
        )
        .child(detail)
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
        .children(
            snapshot
                .rewrite_chain
                .iter()
                .enumerate()
                .map(|(ix, (provider, model))| {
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
                        .child(div().font_semibold().child(format!(
                            "{}. {}",
                            ix + 1,
                            provider_label(*provider)
                        )))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{model} • {readiness}")),
                        )
                }),
        );

    let pick = on_pick_provider.clone();
    let save = on_save_key.clone();
    let add_panel = section_panel("Or Paste a Key by Hand", cx)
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
        .child(note_text(match form.provider {
            LlmProvider::Groq => "Free key: sign in at console.groq.com, open API Keys, create a key.",
            LlmProvider::Gemini => "Free key: sign in at aistudio.google.com with a Google account, click Get API key.",
            LlmProvider::Cloudflare => "Free tier: in the Cloudflare dashboard, create an API token from the Workers AI template. Leave Account ID empty and Syndicate looks it up.",
            _ => "",
        }, cx))
        .child(
            h_flex()
                .gap_2()
                .child(div().w(px(220.)).child(Input::new(form.name)))
                .child(div().flex_1().child(Input::new(form.key))),
        )
        .when(form.provider == LlmProvider::Cloudflare, |this| this.child(Input::new(form.account)))
        .child(
            h_flex().child(
                Button::new("save-ai-key")
                    .small()
                    .primary()
                    .icon(IconName::Plus)
                    .label(format!("Save {} Key", provider_label(form.provider)))
                    .on_click(move |_, window, cx| save(window, cx)),
            ),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!("Keys are encrypted with AES-GCM-256 before they touch SQLite. Vault key: {}.", snapshot.master_key_source)),
        );

    let keys_panel = section_panel("Stored Keys", cx)
        .when(snapshot.ai_keys.is_empty(), |this| {
            this.child(note_text(
                "No keys yet. Add a Groq, Gemini or Cloudflare key above to start drafting.",
                cx,
            ))
        })
        .children(snapshot.ai_keys.iter().map(|key| {
            let id = key.id;
            let active = key.is_active;
            let status = match key.rate_limit_reset_at {
                _ if !active => "paused".to_string(),
                Some(until) if until > now_ms => {
                    format!("cooling down {}s", (until - now_ms + 999) / 1000)
                }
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
                        .child(div().font_semibold().child(format!(
                            "{} • {}",
                            provider_label(key.provider),
                            key.secret_name
                        )))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "{}{} • used {} times • {}",
                                    key.masked_id,
                                    key.account_id
                                        .as_deref()
                                        .map(|a| format!(" • account {a}"))
                                        .unwrap_or_default(),
                                    key.usage_count,
                                    status
                                )),
                        ),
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

    v_flex()
        .gap_4()
        .child(chain_panel)
        .child(add_panel)
        .child(keys_panel)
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
            section_panel("Or Paste a Token by Hand", cx)
                .child(note_text("A Page token connects that Page. A user token connects every Page you manage, and is extended to a long-lived one first when your Meta app is saved above. Stored encrypted.", cx))
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(token_input)))
                        .child(
                            Button::new("connect-fb-page")
                                .primary()
                                .icon(IconName::Plus)
                                .label(if page_task_running { "Checking..." } else { "Connect Page" })
                                .disabled(page_task_running)
                                .on_click(move |_, window, cx| connect(window, cx)),
                        ),
                ),
        )
        .child(
            section_panel("Connected Facebook Pages", cx)
                .when(snapshot.pages.is_empty(), |this| {
                    this.child(note_text("No Facebook Pages connected yet.", cx))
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
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(div().flex_1().min_w_0().child(note_text(format!(
                            "When on, every {} minutes Syndicate searches for stories, adds new outlets to live posts and writes drafts. Approved drafts are posted one at a time between {:02}:00 and {:02}:00, at least {} minutes apart, up to {} a day. Nothing is posted without your approval. Change these under Automatic Posting below.",
                            snapshot.poll_interval_minutes,
                            policy.window_start_hour,
                            policy.window_end_hour,
                            policy.min_gap_minutes,
                            policy.max_posts_per_day
                        ), cx)))
                        .child(
                            Button::new("toggle-automation")
                                .small()
                                .when(!enabled, |b| b.primary())
                                .icon(if enabled { IconName::CircleX } else { IconName::Check })
                                .label(if enabled { "Turn Off" } else { "Turn On" })
                                .on_click(move |_, window, cx| set_automation(!enabled, window, cx)),
                        ),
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
            section_panel("Where Your Data Lives", cx)
                .child(note_text(format!("Database: {db_path}"), cx))
                .child(note_text("Images and cards are kept in the media folder next to it. Back up this folder (including vault.key) to move Syndicate to another PC.", cx)),
        )
}
