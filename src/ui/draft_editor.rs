//! Review Gate detail pane: edit a draft's headline and caption, preview its card,
//! then approve, reject or publish it.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::base::{Disableable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::db::Database;
use crate::domain::{DraftStatus, NicheDraft, PostMode};

/// What the person asked for; the shell owns approving, rejecting and publishing.
pub enum DraftEvent {
    Approve(i64),
    Reject(i64),
    Publish(i64),
    /// Text was saved, so the queue should refresh.
    Saved,
}

pub fn status_label(status: DraftStatus) -> &'static str {
    match status {
        DraftStatus::New | DraftStatus::Drafted => "Needs review",
        DraftStatus::Approved => "Approved",
        DraftStatus::Publishing => "Publishing",
        DraftStatus::Published => "Published",
        DraftStatus::Rejected => "Rejected",
        DraftStatus::DeadLetter => "Failed",
    }
}

fn mode_label(mode: PostMode) -> &'static str {
    match mode {
        PostMode::BrandedCard => "Branded card",
        PostMode::SourcePhoto => "Source photo",
        PostMode::Gallery => "Gallery",
        PostMode::LinkCard => "Link preview",
        PostMode::TextOnly => "Text only",
    }
}

fn editable(status: DraftStatus) -> bool {
    !matches!(status, DraftStatus::Publishing | DraftStatus::Published)
}

pub struct DraftEditor {
    db: Arc<Database>,
    data_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    draft: Option<NicheDraft>,
    /// A draft handed over by the shell, applied to the inputs on the next render.
    pending: Option<Option<NicheDraft>>,
    publishing: Option<i64>,
    headline: Entity<InputState>,
    body: Entity<TextareaState>,
    preview: Option<PathBuf>,
    rendering: bool,
    note: Option<SharedString>,
}

impl EventEmitter<DraftEvent> for DraftEditor {}

impl DraftEditor {
    pub fn new(
        db: Arc<Database>,
        data_dir: PathBuf,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let headline = cx.new(|cx| InputState::new(window, cx).placeholder("Headline"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Caption")
                .auto_grow(6, 18)
        });
        Self {
            db,
            data_dir,
            runtime,
            draft: None,
            pending: None,
            publishing: None,
            headline,
            body,
            preview: None,
            rendering: false,
            note: None,
        }
    }

    /// Shows `draft`. Unsaved edits survive a refresh of the same draft.
    pub fn set_draft(
        &mut self,
        draft: Option<NicheDraft>,
        publishing: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        self.publishing = publishing;
        let same = match (&self.draft, &draft) {
            (Some(a), Some(b)) => a.id == b.id,
            (None, None) => true,
            _ => false,
        };
        if same {
            if let (Some(current), Some(new)) = (&mut self.draft, draft) {
                current.status = new.status;
                current.last_error = new.last_error;
                current.other_sources = new.other_sources;
            }
        } else {
            self.pending = Some(draft);
        }
        cx.notify();
    }

    fn apply_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.pending.take() else {
            return;
        };
        let (headline, body) = draft
            .as_ref()
            .map(|d| (d.headline.clone(), d.body.clone()))
            .unwrap_or_default();
        self.headline
            .update(cx, |s, cx| s.set_value(headline, window, cx));
        self.body.update(cx, |s, cx| s.set_value(body, window, cx));
        self.draft = draft;
        self.preview = None;
        self.note = None;
    }

    fn edited_text(&self, cx: &App) -> (String, String) {
        (
            self.headline.read(cx).value().trim().to_string(),
            self.body.read(cx).value().trim().to_string(),
        )
    }

    fn is_dirty(&self, cx: &App) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            let (headline, body) = self.edited_text(cx);
            headline != d.headline.trim() || body != d.body.trim()
        })
    }

    /// Saves edits; returns false (with a note) if they could not be saved.
    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        let (headline, body) = (
            self.headline.read(cx).value().trim().to_string(),
            self.body.read(cx).value().trim().to_string(),
        );
        if headline.is_empty() || body.is_empty() {
            self.note = Some("Headline and caption can't be empty.".into());
            cx.notify();
            return false;
        }
        match self.db.update_draft_content(draft.id, &headline, &body) {
            Ok(true) => {
                draft.headline = headline;
                draft.body = body;
                self.note = Some("Changes saved.".into());
                cx.emit(DraftEvent::Saved);
                cx.notify();
                true
            }
            Ok(false) => {
                self.note = Some("This draft can't be edited any more.".into());
                cx.notify();
                false
            }
            Err(error) => {
                self.note = Some(format!("Could not save: {error}").into());
                cx.notify();
                false
            }
        }
    }

    /// Saves pending edits first, then asks the shell to act.
    fn act(&mut self, event: fn(i64) -> DraftEvent, cx: &mut Context<Self>) {
        let Some(id) = self.draft.as_ref().map(|d| d.id) else {
            return;
        };
        if self.is_dirty(cx) && !self.save(cx) {
            return;
        }
        cx.emit(event(id));
    }

    fn render_card(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.draft.as_ref().map(|d| d.id) else {
            return;
        };
        if self.rendering {
            return;
        }
        let headline = self.edited_text(cx).0;
        self.rendering = true;
        self.note = Some("Rendering the card with your local browser...".into());
        cx.notify();
        let (db, data_dir, runtime) =
            (self.db.clone(), self.data_dir.clone(), self.runtime.clone());
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    crate::publisher::render_draft_preview(&db, &data_dir, id, &headline).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.rendering = false;
                match result {
                    Ok(Ok(path)) => {
                        this.preview = Some(path);
                        this.note = None;
                    }
                    Ok(Err(error)) => this.note = Some(format!("Preview failed: {error:#}").into()),
                    Err(error) => this.note = Some(format!("Preview task failed: {error}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for DraftEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.apply_pending(window, cx);
        let panel = v_flex()
            .flex_1()
            .min_w_0()
            .p_4()
            .gap_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().group_box);

        let Some(draft) = self.draft.clone() else {
            return panel.child(muted(
                "Pick a draft on the left to edit it, preview its card and approve it.",
                cx,
            ));
        };
        let status = draft.status;
        let can_edit = editable(status);
        let dirty = self.is_dirty(cx);
        let busy = self.publishing.is_some();

        let meta = format!(
            "{} • {} • {} • from {}",
            status_label(status),
            draft.niche_name,
            mode_label(draft.post_mode),
            draft.source_name
        );

        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .when(can_edit, |row| {
                row.child(
                    Button::new("draft-save")
                        .small()
                        .icon(IconName::Check)
                        .label("Save Changes")
                        .disabled(!dirty)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save(cx);
                        })),
                )
            })
            .when(
                matches!(
                    status,
                    DraftStatus::New
                        | DraftStatus::Drafted
                        | DraftStatus::Rejected
                        | DraftStatus::DeadLetter
                ),
                |row| {
                    row.child(
                        Button::new("draft-approve")
                            .small()
                            .primary()
                            .icon(IconName::Check)
                            .label(match status {
                                DraftStatus::DeadLetter => "Approve Again",
                                _ => "Approve",
                            })
                            .on_click(
                                cx.listener(|this, _, _, cx| this.act(DraftEvent::Approve, cx)),
                            ),
                    )
                },
            )
            .when(
                matches!(status, DraftStatus::Approved | DraftStatus::Publishing),
                |row| {
                    row.child(
                        Button::new("draft-publish")
                            .small()
                            .primary()
                            .icon(IconName::Globe)
                            .label(
                                if self.publishing == Some(draft.id)
                                    || status == DraftStatus::Publishing
                                {
                                    "Publishing..."
                                } else {
                                    "Publish Now"
                                },
                            )
                            .disabled(busy || status == DraftStatus::Publishing)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.act(DraftEvent::Publish, cx)),
                            ),
                    )
                },
            )
            .when(
                !matches!(
                    status,
                    DraftStatus::Publishing | DraftStatus::Published | DraftStatus::Rejected
                ),
                |row| {
                    row.child(
                        Button::new("draft-reject")
                            .small()
                            .ghost()
                            .icon(IconName::CircleX)
                            .label("Reject")
                            .on_click(
                                cx.listener(|this, _, _, cx| this.act(DraftEvent::Reject, cx)),
                            ),
                    )
                },
            );

        let content_font = crate::ui::fonts::font_for(
            &format!(
                "{}{}",
                self.headline.read(cx).value(),
                self.body.read(cx).value()
            ),
            cx,
        );
        let editor = v_flex()
            .when_some(content_font, |this, font| {
                this.font_family(font)
                    .font_weight(crate::ui::fonts::BENGALI_BODY_WEIGHT)
            })
            .flex_1()
            .min_w(px(320.))
            .gap_2()
            .child(muted("Headline", cx).font_semibold())
            .child(Input::new(&self.headline).disabled(!can_edit))
            .child(muted("Caption", cx).font_semibold())
            .child(Textarea::new(&self.body).disabled(!can_edit))
            .when_some(draft.engagement_question.clone(), |this, q| {
                this.child(muted(format!("Closing question: {q}"), cx))
            })
            .when(!draft.hashtags.is_empty(), |this| {
                this.child(muted(
                    draft
                        .hashtags
                        .iter()
                        .map(|t| format!("#{}", t.trim_start_matches('#')))
                        .collect::<Vec<_>>()
                        .join(" "),
                    cx,
                ))
            })
            .when(!draft.other_sources.is_empty(), |this| {
                this.child(muted(
                    format!(
                        "Also reported by: {}",
                        draft
                            .other_sources
                            .iter()
                            .map(|s| s.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    cx,
                ))
            });

        let card = v_flex()
            .w(px(300.))
            .flex_shrink_0()
            .gap_2()
            .child(muted("Card", cx).font_semibold())
            .child(match &self.preview {
                Some(path) => img(path.clone())
                    .w_full()
                    .rounded(cx.theme().radius)
                    .into_any_element(),
                None => div()
                    .h(px(200.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_dashed()
                    .border_color(cx.theme().border)
                    .child(muted(
                        if draft.post_mode == PostMode::BrandedCard {
                            "Not rendered yet"
                        } else {
                            "This niche doesn't post cards"
                        },
                        cx,
                    ))
                    .into_any_element(),
            })
            .child(
                Button::new("draft-render-card")
                    .small()
                    .icon(IconName::Eye)
                    .label(if self.rendering {
                        "Rendering..."
                    } else {
                        "Preview Card"
                    })
                    .disabled(self.rendering)
                    .on_click(cx.listener(|this, _, _, cx| this.render_card(cx))),
            );

        panel
            .child(muted(meta, cx))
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
            .when_some(self.note.clone(), |this, note| this.child(muted(note, cx)))
            .child(actions)
            .child(h_flex().gap_4().items_start().child(editor).child(card))
    }
}
