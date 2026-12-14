//! One-click free AI keys: open the provider's key page in the person's own browser, then
//! pick up the key when they copy it, check it with the provider and save it encrypted.
//! The person signs up or signs in themselves; the app never sees their password.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::base::{Disableable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ai::key_check;
use crate::db::Database;
use crate::domain::LlmProvider;

/// Emitted after a key for this provider is checked and saved.
pub struct KeySaved(pub LlmProvider);

const PROVIDERS: [LlmProvider; 3] = [
    LlmProvider::Groq,
    LlmProvider::Gemini,
    LlmProvider::Cloudflare,
];
const WAIT: Duration = Duration::from_secs(600);

enum Stage {
    Idle,
    Waiting {
        provider: LlmProvider,
        since: Instant,
        ignore: Option<String>,
    },
    Checking(LlmProvider),
}

pub struct KeySetup {
    db: Arc<Database>,
    master_key: Arc<String>,
    runtime: tokio::runtime::Handle,
    stage: Stage,
    note: Option<SharedString>,
    _poll: Option<Task<()>>,
}

impl EventEmitter<KeySaved> for KeySetup {}

fn name(provider: LlmProvider) -> &'static str {
    match provider {
        LlmProvider::Groq => "Groq",
        LlmProvider::Gemini => "Google Gemini",
        LlmProvider::Cloudflare => "Cloudflare Workers AI",
        _ => "",
    }
}

impl KeySetup {
    pub fn new(
        db: Arc<Database>,
        master_key: Arc<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            db,
            master_key,
            runtime,
            stage: Stage::Idle,
            note: None,
            _poll: None,
        }
    }

    fn start(&mut self, provider: LlmProvider, cx: &mut Context<Self>) {
        let Some(url) = key_check::key_page(provider) else {
            return;
        };
        // Whatever was copied before the click is not the new key.
        let ignore = cx.read_from_clipboard().and_then(|c| c.text());
        self.stage = Stage::Waiting {
            provider,
            since: Instant::now(),
            ignore,
        };
        self.note = None;
        cx.open_url(url);
        self._poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                let keep_going = this
                    .update(cx, |this, cx| this.poll_clipboard(cx))
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// Returns false once waiting is over.
    fn poll_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        let Stage::Waiting {
            provider,
            since,
            ignore,
        } = &self.stage
        else {
            return false;
        };
        let provider = *provider;
        if since.elapsed() > WAIT {
            self.stage = Stage::Idle;
            self.note = Some(
                "Stopped waiting for a key. Click the button again when you are ready.".into(),
            );
            cx.notify();
            return false;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return true;
        };
        if ignore.as_deref() == Some(text.as_str()) {
            return true;
        }
        let Some(key) = key_check::find_key(provider, &text) else {
            return true;
        };
        self.check_and_save(provider, key, cx);
        false
    }

    fn check_and_save(&mut self, provider: LlmProvider, key: String, cx: &mut Context<Self>) {
        self.stage = Stage::Checking(provider);
        cx.notify();
        let runtime = self.runtime.clone();
        cx.spawn(async move |this, cx| {
            let check_key = key.clone();
            let result = runtime
                .spawn(async move { key_check::verify(provider, &check_key).await })
                .await
                .map_err(anyhow::Error::from)
                .and_then(|r| r);
            let _ = this.update(cx, |this, cx| {
                this.stage = Stage::Idle;
                match result {
                    Ok(verified) => {
                        let count = this
                            .db
                            .list_ai_secrets()
                            .map(|keys| keys.iter().filter(|k| k.provider == provider).count())
                            .unwrap_or(0);
                        let label = format!("{}-{}", provider.as_str(), count + 1);
                        let ext = verified
                            .account_id
                            .as_ref()
                            .map(|id| serde_json::json!({ "account_id": id }));
                        match this.db.save_ai_secret(provider, &label, &key, &this.master_key, ext.as_ref()) {
                            Ok(_) => {
                                // Don't leave a live key sitting in the clipboard.
                                if cx.read_from_clipboard().and_then(|c| c.text()).is_some_and(|t| t.contains(&key)) {
                                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                                }
                                let account = verified
                                    .account_name
                                    .map(|n| format!(" for account {n}"))
                                    .unwrap_or_default();
                                this.note = Some(format!(
                                    "{} key checked and saved encrypted as \"{label}\"{account}. It was cleared from your clipboard.",
                                    name(provider)
                                ).into());
                                cx.emit(KeySaved(provider));
                            }
                            Err(e) => this.note = Some(format!("The key works but could not be saved: {e}").into()),
                        }
                        if provider == LlmProvider::Cloudflare && ext.is_none() {
                            this.note = Some("Token saved, but Cloudflare did not say which account it is for. Add the account ID with the form below.".into());
                        }
                    }
                    Err(e) => this.note = Some(format!("{e:#} Nothing was saved; copy the key again to retry.").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Idle;
        self._poll = None;
        cx.notify();
    }
}

impl Render for KeySetup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = !matches!(self.stage, Stage::Idle);
        let summaries = self.db.list_ai_key_summaries().unwrap_or_default();
        let saved = |provider: LlmProvider| {
            summaries
                .iter()
                .filter(|k| k.provider == provider && k.is_active)
                .count()
        };
        let all_set = PROVIDERS.iter().all(|p| saved(*p) > 0);
        let cards = PROVIDERS.into_iter().map(|provider| {
            let keys = saved(provider);
            let active = match &self.stage {
                Stage::Waiting { provider: p, .. } | Stage::Checking(p) => *p == provider,
                Stage::Idle => false,
            };
            let status = match &self.stage {
                Stage::Waiting { provider: p, .. } if *p == provider => {
                    Some("Waiting: copy the new key in your browser and it is picked up here.")
                }
                Stage::Checking(p) if *p == provider => {
                    Some("Checking the key with the provider...")
                }
                _ => None,
            };
            v_flex()
                .flex_1()
                .min_w(px(200.))
                .gap_2()
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if active {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().font_semibold().child(name(provider)))
                        .when(keys > 0, |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().success)
                                    .child(if keys == 1 {
                                        "✓ key saved".to_string()
                                    } else {
                                        format!("✓ {keys} keys saved")
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(key_check::key_steps(provider)),
                )
                .child(
                    Button::new(("get-key", provider as usize))
                        .small()
                        .when(keys == 0, |b| b.primary())
                        .icon(if keys == 0 { IconName::Globe } else { IconName::Plus })
                        .label(if keys == 0 { "Get a Free Key" } else { "Change or Add Key" })
                        .tooltip(if keys == 0 {
                            "Opens the provider's key page in your browser"
                        } else {
                            "Opens the key page to make another key. A second key is rotated with the first; remove the old one under Stored Keys to replace it."
                        })
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.start(provider, cx))),
                )
                .when_some(status, |this, s| {
                    this.child(div().text_xs().text_color(cx.theme().primary).child(s))
                })
        });
        crate::ui::views::section_panel(
            if all_set {
                "Your AI Keys"
            } else {
                "Get Free AI Keys in One Click"
            },
            cx,
        )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Opens the provider's key page in your browser. Sign up or sign in there, create a key and copy it: Syndicate notices the copied key, checks it with the provider and saves it encrypted. Your password never passes through the app."),
            )
            .child(h_flex().gap_3().flex_wrap().items_start().children(cards))
            .when(matches!(self.stage, Stage::Waiting { .. }), |this| {
                this.child(
                    h_flex().child(
                        Button::new("cancel-key-wait")
                            .xsmall()
                            .ghost()
                            .label("Stop Waiting")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                    ),
                )
            })
            .when_some(self.note.clone(), |this, note| {
                this.child(div().text_xs().child(note))
            })
    }
}
