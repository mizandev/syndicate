//! Editable app settings (stored in `global_settings`), validated before saving.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::base::{Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::db::Database;

#[derive(Clone, Copy)]
enum Kind {
    Int {
        min: i64,
        max: i64,
    },
    Float {
        min: f64,
        max: f64,
    },
    Bool,
    /// Posting window such as `08-23` (24-hour clock, may wrap past midnight).
    Hours,
    /// Graph API version such as `v26.0`.
    GraphVersion,
    /// Optional path to an existing file.
    OptionalFile,
    Url,
}

struct Spec {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
    default: &'static str,
    /// One-click choices shown under the field; the box still takes any valid value.
    presets: &'static [(&'static str, &'static str)],
}

const GROUPS: &[(&str, &[Spec])] = &[
    (
        "Automatic Posting",
        &[
            Spec {
                key: "scheduler.posting_hours",
                label: "Posting hours",
                help: "Local 24-hour window for automatic posts, e.g. 08-23. 22-06 runs overnight.",
                kind: Kind::Hours,
                default: "08-23",
                presets: &[
                    ("Daytime", "08-23"),
                    ("Office hours", "09-18"),
                    ("Evening", "16-23"),
                    ("Overnight", "22-06"),
                    ("All day", "00-24"),
                ],
            },
            Spec {
                key: "scheduler.min_minutes_between_posts",
                label: "Minutes between posts",
                help: "Smallest gap between two automatic posts on a Page.",
                kind: Kind::Int { min: 1, max: 1440 },
                default: "30",
                presets: &[
                    ("15 min", "15"),
                    ("30 min", "30"),
                    ("1 hour", "60"),
                    ("2 hours", "120"),
                ],
            },
            Spec {
                key: "scheduler.max_posts_per_day",
                label: "Posts per day",
                help: "Most automatic posts per day. Manual Publish ignores this.",
                kind: Kind::Int { min: 0, max: 100 },
                default: "12",
                presets: &[
                    ("4", "4"),
                    ("8", "8"),
                    ("12", "12"),
                    ("24", "24"),
                    ("None", "0"),
                ],
            },
            Spec {
                key: "scheduler.poll_interval_minutes",
                label: "Search every (minutes)",
                help: "How often the scheduler looks for new stories.",
                kind: Kind::Int { min: 5, max: 1440 },
                default: "30",
                presets: &[
                    ("15 min", "15"),
                    ("30 min", "30"),
                    ("1 hour", "60"),
                    ("3 hours", "180"),
                ],
            },
            Spec {
                key: "scheduler.auto_draft",
                label: "Write drafts automatically",
                help: "After each search, the AI drafts new stories for review.",
                kind: Kind::Bool,
                default: "true",
                presets: &[],
            },
        ],
    ),
    (
        "AI Writing",
        &[
            Spec {
                key: "ai.drafts_per_niche_per_run",
                label: "Drafts per niche per run",
                help: "Caps AI calls per run so free-tier limits last the day.",
                kind: Kind::Int { min: 1, max: 50 },
                default: "10",
                presets: &[("3", "3"), ("5", "5"), ("10", "10"), ("20", "20")],
            },
            Spec {
                key: "ai.bengali_english_bridge",
                label: "Bengali quality bridge",
                help: "For Bengali posts from Bengali sources, translate to English first, then write. Better quality, one extra AI call.",
                kind: Kind::Bool,
                default: "true",
                presets: &[],
            },
        ],
    ),
    (
        "Duplicate Stories",
        &[
            Spec {
                key: "dedupe.fuzzy_threshold",
                label: "Same-story match (0.50 to 0.99)",
                help: "How alike two headlines must be to count as one story. Higher merges less.",
                kind: Kind::Float {
                    min: 0.5,
                    max: 0.99,
                },
                default: "0.82",
                presets: &[("Loose", "0.75"), ("Balanced", "0.82"), ("Strict", "0.90")],
            },
            Spec {
                key: "dedupe.window_hours",
                label: "Compare with last (hours)",
                help: "How far back new headlines are checked for duplicates.",
                kind: Kind::Int { min: 1, max: 336 },
                default: "72",
                presets: &[("1 day", "24"), ("3 days", "72"), ("1 week", "168")],
            },
            Spec {
                key: "facebook.update_live_post_on_duplicate",
                label: "Add new outlets to live posts",
                help: "When another outlet covers a posted story, add it to that post's sources comment.",
                kind: Kind::Bool,
                default: "true",
                presets: &[],
            },
        ],
    ),
    (
        "Advanced",
        &[
            Spec {
                key: "facebook.graph_api_version",
                label: "Facebook Graph API version",
                help: "Change only if Meta retires this version.",
                kind: Kind::GraphVersion,
                default: "v26.0",
                presets: &[("v26.0 (current)", "v26.0")],
            },
            Spec {
                key: "browser.headless_path",
                label: "Browser for cards (optional)",
                help: "Leave empty to find Edge or Chrome automatically.",
                kind: Kind::OptionalFile,
                default: "",
                presets: &[],
            },
            Spec {
                key: "ai.ollama_base_url",
                label: "Local Ollama URL (optional, used last)",
                help: "Only used if you run Ollama yourself. Cloud free tiers are always tried first.",
                kind: Kind::Url,
                default: "http://localhost:11434/v1",
                presets: &[("This PC", "http://localhost:11434/v1")],
            },
        ],
    ),
];

fn data_type(kind: Kind) -> &'static str {
    match kind {
        Kind::Int { .. } => "integer",
        Kind::Float { .. } => "float",
        Kind::Bool => "boolean",
        _ => "string",
    }
}

/// Validates and normalizes one value, or explains what is wrong.
fn validate(spec: &Spec, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    let bad = |why: &str| Err(format!("{}: {why}", spec.label));
    match spec.kind {
        Kind::Int { min, max } => match value.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(n.to_string()),
            _ => bad(&format!("enter a whole number from {min} to {max}.")),
        },
        Kind::Float { min, max } => match value.parse::<f64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(format!("{n:.2}")),
            _ => bad(&format!("enter a number from {min:.2} to {max:.2}.")),
        },
        Kind::Bool => Ok(if value == "true" { "true" } else { "false" }.into()),
        Kind::Hours => {
            let parsed = value.split_once('-').and_then(|(a, b)| {
                Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?))
            });
            match parsed {
                Some((a, b)) if a < 24 && b <= 24 && a != b => Ok(format!("{a:02}-{b:02}")),
                _ => bad("use start-end hours such as 08-23."),
            }
        }
        Kind::GraphVersion => {
            let ok = value.strip_prefix('v').is_some_and(|rest| {
                rest.split_once('.').is_some_and(|(a, b)| {
                    !a.is_empty()
                        && !b.is_empty()
                        && a.chars().all(|c| c.is_ascii_digit())
                        && b.chars().all(|c| c.is_ascii_digit())
                })
            });
            if ok {
                Ok(value.into())
            } else {
                bad("use a version such as v26.0.")
            }
        }
        Kind::OptionalFile => {
            if value.is_empty() || std::path::Path::new(value).is_file() {
                Ok(value.into())
            } else {
                bad("that file does not exist.")
            }
        }
        Kind::Url => match url::Url::parse(value) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => Ok(value.into()),
            _ => bad("enter an http:// or https:// address."),
        },
    }
}

/// Emitted after settings are saved.
pub struct SettingsSaved;

pub struct SettingsPanel {
    db: Arc<Database>,
    inputs: HashMap<&'static str, Entity<InputState>>,
    toggles: HashMap<&'static str, bool>,
    note: Option<SharedString>,
    bengali_font: Entity<crate::ui::fonts::FontPicker>,
    _font_sub: Subscription,
}

impl EventEmitter<SettingsSaved> for SettingsPanel {}

impl SettingsPanel {
    pub fn new(
        db: Arc<Database>,
        data_dir: std::path::PathBuf,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut inputs = HashMap::new();
        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            if !matches!(spec.kind, Kind::Bool) {
                let placeholder = spec.default;
                inputs.insert(
                    spec.key,
                    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)),
                );
            }
        }
        let bengali_font = cx.new(|cx| {
            crate::ui::fonts::FontPicker::new(data_dir, runtime, "UN Bangla (built in)", window, cx)
        });
        // The app font applies as soon as it is picked; no Save needed.
        let font_sub = cx.subscribe(
            &bengali_font,
            |this: &mut Self, _, picked: &crate::ui::fonts::FontPicked, cx| {
                let key = crate::fonts::UI_BENGALI_FONT_SETTING;
                match this.db.set_setting(key, &picked.0, "string") {
                    Ok(()) => crate::ui::fonts::set_bengali_font(Some(&picked.0), cx),
                    Err(error) => {
                        this.note = Some(format!("Could not save the font: {error}").into())
                    }
                }
                cx.refresh_windows();
            },
        );
        let mut this = Self {
            db,
            inputs,
            toggles: HashMap::new(),
            note: None,
            bengali_font,
            _font_sub: font_sub,
        };
        this.reload(window, cx);
        this
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let spec = self
            .db
            .get_setting(crate::fonts::UI_BENGALI_FONT_SETTING)
            .ok()
            .flatten();
        self.bengali_font
            .update(cx, |picker, cx| picker.set_current(spec.as_deref(), cx));
        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            let value = self
                .db
                .get_setting(spec.key)
                .ok()
                .flatten()
                .unwrap_or_else(|| spec.default.to_string());
            match self.inputs.get(spec.key) {
                Some(input) => input.update(cx, |state, cx| state.set_value(value, window, cx)),
                None => {
                    self.toggles
                        .insert(spec.key, matches!(value.trim(), "true" | "1" | "yes"));
                }
            }
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let mut values = Vec::new();
        let mut errors = Vec::new();
        for spec in GROUPS.iter().flat_map(|(_, specs)| specs.iter()) {
            let raw = match self.inputs.get(spec.key) {
                Some(input) => input.read(cx).value().to_string(),
                None => self
                    .toggles
                    .get(spec.key)
                    .copied()
                    .unwrap_or(false)
                    .to_string(),
            };
            match validate(spec, &raw) {
                Ok(value) => values.push((spec, value)),
                Err(error) => errors.push(error),
            }
        }
        if !errors.is_empty() {
            self.note = Some(errors.join("  ").into());
            cx.notify();
            return;
        }
        let failed = values
            .iter()
            .filter_map(|(spec, value)| {
                self.db
                    .set_setting(spec.key, value, data_type(spec.kind))
                    .err()
                    .map(|e| format!("{}: {e}", spec.label))
            })
            .collect::<Vec<_>>();
        cx.emit(SettingsSaved);
        self.note = Some(if failed.is_empty() {
            "Settings saved. The scheduler picks them up on its next check (within a minute)."
                .into()
        } else {
            format!("Some settings were not saved: {}", failed.join("; ")).into()
        });
        cx.notify();
    }
}

impl SettingsPanel {
    /// One-click choices for a setting: its presets, and for the browser the copies of
    /// Edge or Chrome found on this PC plus a file picker.
    fn choice_row(&self, spec: &'static Spec, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.inputs.get(spec.key)?.clone();
        let current = input.read(cx).value().trim().to_string();
        let mut choices: Vec<(SharedString, String)> = spec
            .presets
            .iter()
            .map(|(label, value)| ((*label).into(), (*value).to_string()))
            .collect();
        let is_file = matches!(spec.kind, Kind::OptionalFile);
        if is_file {
            choices.push(("Find automatically".into(), String::new()));
            if let Some(found) = crate::fetcher::find_local_chromium(None) {
                let name = if found.to_string_lossy().to_lowercase().contains("edge") {
                    "Microsoft Edge on this PC"
                } else {
                    "Google Chrome on this PC"
                };
                choices.push((name.into(), found.to_string_lossy().to_string()));
            }
        }
        if choices.is_empty() {
            return None;
        }
        let key = spec.key;
        let mut row = h_flex().gap_1().flex_wrap().pt_1();
        for (ix, (label, value)) in choices.into_iter().enumerate() {
            let input = input.clone();
            row = row.child(
                Button::new(SharedString::from(format!("choice-{key}-{ix}")))
                    .xsmall()
                    .ghost()
                    .selected(current == value)
                    .label(label)
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let value = value.clone();
                        input.update(cx, |state, cx| state.set_value(value, window, cx));
                        cx.notify();
                    })),
            );
        }
        if is_file {
            let input = input.clone();
            row = row.child(
                Button::new(SharedString::from(format!("choice-{key}-pick")))
                    .xsmall()
                    .ghost()
                    .icon(IconName::FolderOpen)
                    .label("Choose...")
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let paths = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some("Use this browser".into()),
                        });
                        let input = input.clone();
                        cx.spawn_in(window, async move |_, cx| {
                            if let Ok(Ok(Some(paths))) = paths.await
                                && let Some(path) = paths.into_iter().next()
                            {
                                let value = path.to_string_lossy().to_string();
                                let _ = cx.update(|window, cx| {
                                    input
                                        .update(cx, |state, cx| state.set_value(value, window, cx));
                                });
                            }
                        })
                        .detach();
                    })),
            );
        }
        Some(row.into_any_element())
    }
}

impl Render for SettingsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = GROUPS.iter().map(|(title, specs)| {
            let rows = specs.iter().enumerate().map(|(ix, spec)| {
                let control = match self.inputs.get(spec.key) {
                    Some(input) => div()
                        .w(px(220.))
                        .flex_shrink_0()
                        .child(Input::new(input).small())
                        .into_any_element(),
                    None => {
                        let key = spec.key;
                        let on = self.toggles.get(key).copied().unwrap_or(false);
                        Button::new(SharedString::from(format!("setting-{key}-{ix}")))
                            .small()
                            .selected(on)
                            .icon(if on { IconName::Check } else { IconName::Minus })
                            .label(if on { "On" } else { "Off" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let current = this.toggles.get(key).copied().unwrap_or(false);
                                this.toggles.insert(key, !current);
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                };
                h_flex()
                    .gap_4()
                    .py_1()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_semibold().child(spec.label))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(spec.help),
                            )
                            .when_some(self.choice_row(spec, cx), |this, row| this.child(row)),
                    )
                    .child(control)
            });
            let rows: Vec<_> = rows.collect();
            crate::ui::views::section_panel(title, cx).children(rows)
        });
        let groups: Vec<_> = groups.collect();

        v_flex()
            .gap_3()
            .children(groups)
            .child(
                crate::ui::views::section_panel("Bengali Font in the App", cx)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Used for Bengali headlines, articles and drafts on these screens. Changes apply right away. Card fonts are set per niche in Brand Studio."),
                    )
                    .child(self.bengali_font.clone()),
            )
            .when_some(self.note.clone(), |this, note| {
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
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("settings-save")
                            .primary()
                            .icon(IconName::Check)
                            .label("Save Settings")
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    )
                    .child(
                        Button::new("settings-discard")
                            .ghost()
                            .label("Discard Changes")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.note = None;
                                this.reload(window, cx);
                            })),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{GROUPS, validate};

    fn spec(key: &str) -> &'static super::Spec {
        GROUPS
            .iter()
            .flat_map(|(_, s)| s.iter())
            .find(|s| s.key == key)
            .unwrap()
    }

    #[test]
    fn validates_values() {
        assert_eq!(
            validate(spec("scheduler.posting_hours"), "8-23").unwrap(),
            "08-23"
        );
        assert!(validate(spec("scheduler.posting_hours"), "8-8").is_err());
        assert!(validate(spec("scheduler.max_posts_per_day"), "500").is_err());
        assert_eq!(
            validate(spec("dedupe.fuzzy_threshold"), "0.8").unwrap(),
            "0.80"
        );
        assert!(validate(spec("facebook.graph_api_version"), "26").is_err());
        assert!(validate(spec("facebook.graph_api_version"), "v26.0").is_ok());
        assert!(validate(spec("browser.headless_path"), "").is_ok());
        assert!(validate(spec("ai.ollama_base_url"), "ftp://x").is_err());
    }

    #[test]
    fn defaults_are_valid() {
        for spec in GROUPS.iter().flat_map(|(_, s)| s.iter()) {
            assert!(validate(spec, spec.default).is_ok(), "{}", spec.key);
        }
    }
}
