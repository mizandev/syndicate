//! Guided Facebook setup: open each Facebook screen in the person's browser and pick up
//! what they copy (App ID, App Secret, access token), so nothing has to be typed.
//! Signing in, creating the Page and approving permissions stay with the person.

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

use crate::db::Database;
use crate::publisher::connect;

/// Emitted after Pages were connected or the Meta app was saved.
pub struct FacebookChanged;

#[derive(Clone, Copy, PartialEq)]
enum Watch {
    None,
    App,
    Token,
}

pub struct FacebookSetup {
    db: Arc<Database>,
    master_key: Arc<String>,
    runtime: tokio::runtime::Handle,
    app_id: Option<String>,
    pending_app_id: Option<String>,
    pending_secret: Option<String>,
    watch: Watch,
    since: Instant,
    last_clip: Option<String>,
    busy: bool,
    note: Option<SharedString>,
    _poll: Option<Task<()>>,
}

impl EventEmitter<FacebookChanged> for FacebookSetup {}

const WAIT: Duration = Duration::from_secs(900);

impl FacebookSetup {
    pub fn new(
        db: Arc<Database>,
        master_key: Arc<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        let app_id = db.facebook_app_id().ok().flatten();
        Self {
            db,
            master_key,
            runtime,
            app_id,
            pending_app_id: None,
            pending_secret: None,
            watch: Watch::None,
            since: Instant::now(),
            last_clip: None,
            busy: false,
            note: None,
            _poll: None,
        }
    }

    fn start_watch(&mut self, watch: Watch, url: String, cx: &mut Context<Self>) {
        self.watch = watch;
        self.since = Instant::now();
        // What was copied before the click is not what we are waiting for.
        self.last_clip = cx.read_from_clipboard().and_then(|c| c.text());
        self.note = None;
        cx.open_url(&url);
        self._poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                if !this.update(cx, |this, cx| this.poll(cx)).unwrap_or(false) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn stop_watch(&mut self, cx: &mut Context<Self>) {
        self.watch = Watch::None;
        self._poll = None;
        cx.notify();
    }

    /// Returns false when watching is over.
    fn poll(&mut self, cx: &mut Context<Self>) -> bool {
        if self.watch == Watch::None || self.busy {
            return self.watch != Watch::None;
        }
        if self.since.elapsed() > WAIT {
            self.watch = Watch::None;
            self.note = Some(
                "Stopped watching the clipboard. Click the button again when you are ready.".into(),
            );
            cx.notify();
            return false;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return true;
        };
        if self.last_clip.as_deref() == Some(text.as_str()) {
            return true;
        }
        self.last_clip = Some(text.clone());
        let text = text.trim().to_string();
        match self.watch {
            Watch::App => {
                if connect::looks_like_app_id(&text) {
                    self.pending_app_id = Some(text);
                    self.note = Some(
                        "Got the App ID. Now click Show next to App Secret and copy it.".into(),
                    );
                } else if connect::looks_like_app_secret(&text) {
                    self.pending_secret = Some(text);
                    self.note = Some("Got the App Secret. Now copy the App ID.".into());
                    clear_clipboard(cx);
                }
                if self.pending_app_id.is_some() && self.pending_secret.is_some() {
                    self.save_app(cx);
                    return false;
                }
                cx.notify();
                true
            }
            Watch::Token => {
                if connect::looks_like_token(&text) {
                    clear_clipboard(cx);
                    self.connect(text, cx);
                    return false;
                }
                true
            }
            Watch::None => false,
        }
    }

    fn save_app(&mut self, cx: &mut Context<Self>) {
        let (Some(app_id), Some(secret)) = (self.pending_app_id.take(), self.pending_secret.take())
        else {
            return;
        };
        self.watch = Watch::None;
        self.busy = true;
        self.note = Some("Checking the app with Facebook...".into());
        cx.notify();
        let (db, master_key, runtime) = (
            self.db.clone(),
            self.master_key.clone(),
            self.runtime.clone(),
        );
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    let version = db
                        .get_setting("facebook.graph_api_version")?
                        .unwrap_or_else(|| "v26.0".to_string());
                    let name = connect::verify_app(&version, &app_id, &secret).await?;
                    db.save_facebook_app(&app_id, &secret, &master_key)?;
                    anyhow::Ok((app_id, name))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(Ok((app_id, name))) => {
                        this.app_id = Some(app_id);
                        this.note = Some(
                            format!(
                                "Saved Meta app \"{name}\" (secret encrypted). Next: get a token."
                            )
                            .into(),
                        );
                        cx.emit(FacebookChanged);
                    }
                    Ok(Err(e)) => {
                        this.note = Some(format!("{e:#} Copy both again to retry.").into())
                    }
                    Err(e) => this.note = Some(format!("Check failed: {e}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connect(&mut self, token: String, cx: &mut Context<Self>) {
        self.watch = Watch::None;
        self.busy = true;
        self.note = Some("Got the token. Connecting your Pages...".into());
        cx.notify();
        let (db, master_key, runtime) = (
            self.db.clone(),
            self.master_key.clone(),
            self.runtime.clone(),
        );
        let niche_id = db
            .list_niches()
            .ok()
            .and_then(|n| n.first().map(|n| n.id.clone()));
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(connect::connect_token(db, master_key, niche_id, token))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.note = Some(match result {
                    Ok(Ok(done)) => {
                        cx.emit(FacebookChanged);
                        format!(
                            "Connected {}. {}",
                            done.pages.join(", "),
                            if done.long_lived {
                                "These Page tokens have no expiry date."
                            } else {
                                "Without a saved Meta app these tokens expire with the user token, so set up step 2 and connect again."
                            }
                        )
                    }
                    Ok(Err(e)) => format!("Could not connect: {e:#}"),
                    Err(e) => format!("Connect failed: {e}"),
                }
                .into());
                cx.notify();
            });
        })
        .detach();
    }
}

fn clear_clipboard(cx: &mut Context<FacebookSetup>) {
    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
}

impl Render for FacebookSetup {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = self.db.list_facebook_pages().map(|p| p.len()).unwrap_or(0);
        let watching = self.watch;
        let busy = self.busy;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;

        let step = |n: usize,
                    title: &'static str,
                    done: Option<String>,
                    body: &'static str,
                    buttons: Div| {
            h_flex()
                .w_full()
                .gap_3()
                .items_start()
                .p_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .flex_none()
                        .size(px(26.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if done.is_some() {
                            primary
                        } else {
                            cx.theme().muted
                        })
                        .text_color(if done.is_some() {
                            cx.theme().primary_foreground
                        } else {
                            cx.theme().foreground
                        })
                        .text_sm()
                        .font_semibold()
                        .child(if done.is_some() {
                            "✓".to_string()
                        } else {
                            n.to_string()
                        }),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(div().font_semibold().child(title))
                        .child(div().text_xs().text_color(muted).child(body))
                        .when_some(done, |this, d| {
                            this.child(div().text_xs().text_color(primary).child(d))
                        })
                        .child(buttons.pt_1()),
                )
        };

        let page_buttons = h_flex().gap_2().child(
            Button::new("fb-create-page")
                .small()
                .icon(IconName::Globe)
                .label("Create a Page on Facebook")
                .on_click(cx.listener(|_, _, _, cx| cx.open_url(connect::CREATE_PAGE_URL))),
        );

        let app_id = self.app_id.clone();
        let app_buttons = h_flex()
            .gap_2()
            .child(
                Button::new("fb-create-app")
                    .small()
                    .icon(IconName::Globe)
                    .label("Create a Free Meta App")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_watch(Watch::App, connect::CREATE_APP_URL.to_string(), cx)
                    })),
            )
            .child(
                Button::new("fb-app-settings")
                    .small()
                    .icon(IconName::Copy)
                    .label("I Have an App: Copy Its ID and Secret")
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let url = this
                            .app_id
                            .as_deref()
                            .map(connect::app_settings_url)
                            .unwrap_or_else(|| connect::APPS_URL.to_string());
                        this.start_watch(Watch::App, url, cx)
                    })),
            );

        let token_buttons = h_flex().gap_2().child(
            Button::new("fb-get-token")
                .small()
                .primary()
                .icon(IconName::Globe)
                .label("Get a Token and Connect My Pages")
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| {
                    let url = connect::explorer_url(this.app_id.as_deref());
                    this.start_watch(Watch::Token, url, cx)
                })),
        );

        let watching_text = match watching {
            Watch::App => Some("Watching for the App ID and App Secret you copy..."),
            Watch::Token => Some("Watching for the access token you copy..."),
            Watch::None => None,
        };

        crate::ui::views::section_panel("Connect a Facebook Page", cx)
            .child(div().text_xs().text_color(muted).child(
                "Each button opens the right Facebook screen in your browser. You sign in and click there; Syndicate picks up what you copy, so there is nothing to type. Tokens and the app secret are stored encrypted and cleared from your clipboard.",
            ))
            .child(step(
                1,
                "Have a Facebook Page",
                (pages > 0).then(|| format!("{pages} Page{} connected", if pages == 1 { "" } else { "s" })),
                "Skip this if you already run a Page. Facebook only lets you create Pages yourself, on facebook.com.",
                page_buttons,
            ))
            .child(step(
                2,
                "Your own free Meta app (keeps tokens from expiring)",
                app_id.map(|id| format!("App {id} saved")),
                "Create an app (use case: manage everything on your Page). Then in App settings > Basic, copy the App ID, click Show next to App Secret and copy it.",
                app_buttons,
            ))
            .child(step(
                3,
                "Get a token and connect",
                None,
                "In Graph API Explorer pick your app, add pages_show_list, pages_manage_posts, pages_read_engagement and pages_manage_engagement, click Generate Access Token, allow your Pages, then copy the token.",
                token_buttons,
            ))
            .when_some(watching_text, |this, t| {
                this.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().text_xs().text_color(primary).child(t))
                        .child(
                            Button::new("fb-stop-watch")
                                .xsmall()
                                .ghost()
                                .label("Stop")
                                .on_click(cx.listener(|this, _, _, cx| this.stop_watch(cx))),
                        ),
                )
            })
            .when_some(self.note.clone(), |this, note| this.child(div().text_xs().child(note)))
    }
}
