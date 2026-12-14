//! Facebook post options for each niche: the source line label, hashtags and whether
//! source links go in the first comment. Shown on the Facebook screen.

use std::sync::Arc;

use gpui_kit::base::{Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::db::Database;
use crate::domain::Niche;
use crate::ui::niches::{NichesChanged, parse_hashtags};

pub struct PostingEditor {
    db: Arc<Database>,
    niches: Vec<Niche>,
    niche_id: Option<String>,
    source_label: Entity<InputState>,
    hashtags: Entity<InputState>,
    max_hashtags: Entity<InputState>,
    first_comment_sources: bool,
    note: Option<SharedString>,
    _input_subs: Vec<Subscription>,
}

impl EventEmitter<NichesChanged> for PostingEditor {}

/// Hashtag ideas from a niche's name and keywords: "job circular" becomes #JobCircular.
fn hashtag_ideas(niche: &Niche) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let keywords = niche.topic_keywords.join(",");
    for phrase in std::iter::once(niche.name.as_str()).chain(keywords.split([',', '،', ';'])) {
        let tag: String = phrase
            .split_whitespace()
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<String>()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let tag = format!("#{tag}");
        if tag.chars().count() >= 3 && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags.truncate(6);
    tags
}

impl PostingEditor {
    pub fn new(db: Arc<Database>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |placeholder: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let source_label = input("Sources:");
        let hashtags = input("#Jobs #Bangladesh");
        let max_hashtags = input("5");
        let subs = [&source_label, &hashtags, &max_hashtags]
            .into_iter()
            .map(|input| {
                cx.subscribe(input, |_, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        cx.notify();
                    }
                })
            })
            .collect();
        let mut this = Self {
            db,
            niches: Vec::new(),
            niche_id: None,
            source_label,
            hashtags,
            max_hashtags,
            first_comment_sources: true,
            note: None,
            _input_subs: subs,
        };
        this.reload(None, window, cx);
        this
    }

    /// Reloads niches and shows `niche_id`, the current niche, or the first one.
    pub fn reload(
        &mut self,
        niche_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.niches = self.db.list_niches().unwrap_or_default();
        let target = niche_id
            .or_else(|| self.niche_id.clone())
            .filter(|id| self.niches.iter().any(|n| &n.id == id))
            .or_else(|| self.niches.first().map(|n| n.id.clone()));
        self.niche_id = target.clone();
        let Some(niche) = target.and_then(|id| self.niches.iter().find(|n| n.id == id).cloned())
        else {
            cx.notify();
            return;
        };
        self.first_comment_sources = niche.first_comment_sources;
        for (input, value) in [
            (&self.source_label, niche.source_attribution_label.clone()),
            (&self.hashtags, niche.default_hashtags.join(" ")),
            (&self.max_hashtags, niche.max_hashtags.to_string()),
        ] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
        cx.notify();
    }

    fn text(&self, input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().trim().to_string()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(mut niche) = self
            .niche_id
            .as_ref()
            .and_then(|id| self.niches.iter().find(|n| &n.id == id))
            .cloned()
        else {
            return;
        };
        let Some(max) = self
            .text(&self.max_hashtags, cx)
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= 30)
        else {
            self.note = Some("Max hashtags must be a number from 0 to 30.".into());
            cx.notify();
            return;
        };
        niche.source_attribution_label = self.text(&self.source_label, cx);
        niche.default_hashtags = parse_hashtags(&self.text(&self.hashtags, cx));
        niche.max_hashtags = max;
        niche.first_comment_sources = self.first_comment_sources;
        self.note = Some(match self.db.save_niche(&niche) {
            Ok(()) => format!("Post options saved for {}.", niche.name).into(),
            Err(error) => format!("Could not save: {error}").into(),
        });
        self.niches = self.db.list_niches().unwrap_or_default();
        cx.emit(NichesChanged);
        cx.notify();
    }
}

impl Render for PostingEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = crate::ui::views::section_panel("Post Options per Niche", cx);
        let Some(niche) = self
            .niche_id
            .as_ref()
            .and_then(|id| self.niches.iter().find(|n| &n.id == id))
            .cloned()
        else {
            return panel.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Create a niche first (Niches & Feeds)."),
            );
        };

        let label = |text: &'static str, cx: &App| {
            div()
                .text_xs()
                .font_semibold()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        // One-click choices under a field. `append` adds to or removes from the list.
        let choices = |id: &'static str,
                       input: &Entity<InputState>,
                       options: Vec<String>,
                       append: bool,
                       cx: &mut Context<Self>| {
            let current = input.read(cx).value().to_string();
            h_flex()
                .gap_1()
                .flex_wrap()
                .children(options.into_iter().enumerate().map(|(ix, value)| {
                    let input = input.clone();
                    let selected = if append {
                        current
                            .split_whitespace()
                            .any(|t| t.eq_ignore_ascii_case(&value))
                    } else {
                        current.trim().eq_ignore_ascii_case(&value)
                    };
                    Button::new((id, ix))
                        .xsmall()
                        .ghost()
                        .selected(selected)
                        .label(value.clone())
                        .on_click(cx.listener(move |_, _, window, cx| {
                            let value = value.clone();
                            input.update(cx, |state, cx| {
                                let now = state.value().to_string();
                                let next = if !append {
                                    value
                                } else if now
                                    .split_whitespace()
                                    .any(|t| t.eq_ignore_ascii_case(&value))
                                {
                                    now.split_whitespace()
                                        .filter(|t| !t.eq_ignore_ascii_case(&value))
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                } else {
                                    format!("{} {value}", now.trim()).trim().to_string()
                                };
                                state.set_value(next, window, cx);
                            });
                            cx.notify();
                        }))
                }))
        };
        let source_labels: Vec<String> = if niche.target_language.starts_with("bn") {
            vec!["সূত্র:", "তথ্যসূত্র:", "Sources:"]
        } else {
            vec!["Sources:", "Source:", "Via"]
        }
        .into_iter()
        .map(str::to_string)
        .collect();
        let max_tags: Vec<String> = ["0", "3", "5", "8"].map(str::to_string).to_vec();

        let picker = h_flex()
            .gap_2()
            .flex_wrap()
            .children(self.niches.iter().enumerate().map(|(ix, n)| {
                let id = n.id.clone();
                Button::new(("posting-niche", ix))
                    .small()
                    .selected(self.niche_id.as_deref() == Some(n.id.as_str()))
                    .label(n.name.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.note = None;
                        this.reload(Some(id.clone()), window, cx);
                    }))
            }));
        let first_comment = self.first_comment_sources;
        let col = |title: &'static str, input: &Entity<InputState>, cx: &App| {
            v_flex()
                .flex_1()
                .gap_1()
                .child(label(title, cx))
                .child(Input::new(input))
        };

        panel
            .child(picker)
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        col("Source line label", &self.source_label, cx).child(choices(
                            "posting-source-label",
                            &self.source_label,
                            source_labels,
                            false,
                            cx,
                        )),
                    )
                    .child(
                        col("Max hashtags per post", &self.max_hashtags, cx).child(choices(
                            "posting-max-tags",
                            &self.max_hashtags,
                            max_tags,
                            false,
                            cx,
                        )),
                    ),
            )
            .child(
                col("Default hashtags", &self.hashtags, cx).child(choices(
                    "posting-tag",
                    &self.hashtags,
                    hashtag_ideas(&niche),
                    true,
                    cx,
                )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("The source line names the outlets under each post. Hashtags are added to every post, up to the maximum. Links in the first comment instead of the caption tend to reach more people."),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("posting-first-comment")
                            .small()
                            .selected(first_comment)
                            .icon(if first_comment { IconName::Check } else { IconName::Minus })
                            .label("Source links in first comment")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.first_comment_sources = !this.first_comment_sources;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("posting-save")
                            .small()
                            .primary()
                            .icon(IconName::Check)
                            .label("Save Post Options")
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
            .when_some(self.note.clone(), |p, note| {
                p.child(div().text_xs().child(note))
            })
    }
}
