//! Brand Studio: per-niche post type, card layout and colours, with a live card preview
//! rendered by the local headless Edge/Chrome.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::base::{Disableable, Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    label::Label,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::db::Database;
use crate::domain::{Niche, NicheBranding, PostMode};

/// Colour fields shown in the editor: (label, getter, setter).
type ColorField = (
    &'static str,
    fn(&NicheBranding) -> &str,
    fn(&mut NicheBranding, String),
);

const COLOR_FIELDS: [ColorField; 7] = [
    ("Headline", |b| &b.title_color, |b, v| b.title_color = v),
    (
        "Brand name",
        |b| &b.branding_color,
        |b, v| b.branding_color = v,
    ),
    (
        "Brand bar background",
        |b| &b.second_grid_bg_color,
        |b, v| b.second_grid_bg_color = v,
    ),
    (
        "Brand bar text",
        |b| &b.second_grid_text_color,
        |b, v| b.second_grid_text_color = v,
    ),
    (
        "Divider line",
        |b| &b.divider_color,
        |b, v| b.divider_color = v,
    ),
    (
        "Source bar background",
        |b| &b.third_grid_bg_color,
        |b, v| b.third_grid_bg_color = v,
    ),
    (
        "Source bar text",
        |b| &b.third_grid_text_color,
        |b, v| b.third_grid_text_color = v,
    ),
];

const POST_MODES: [(PostMode, &str, &str); 4] = [
    (
        PostMode::BrandedCard,
        "Branded card",
        "Headline card made from the source photo",
    ),
    (
        PostMode::SourcePhoto,
        "Source photo",
        "The article's own photo, no overlay",
    ),
    (
        PostMode::LinkCard,
        "Link preview",
        "Facebook's link preview of the article",
    ),
    (PostMode::TextOnly, "Text only", "Caption with no image"),
];

const ASPECTS: [(&str, &str); 3] = [
    ("1:1", "Square 1080×1080"),
    ("4:5", "Portrait 1080×1350"),
    ("16:9", "Wide 1280×720"),
];

/// Accepts `#rgb` and `#rrggbb`.
pub fn is_hex_color(value: &str) -> bool {
    let v = value.trim();
    v.starts_with('#') && matches!(v.len(), 4 | 7) && v[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn hex_to_rgb(value: &str) -> Option<u32> {
    if !is_hex_color(value) {
        return None;
    }
    let hex = &value.trim()[1..];
    let full = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        hex.to_string()
    };
    u32::from_str_radix(&full, 16).ok()
}

pub struct BrandStudio {
    db: Arc<Database>,
    data_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    niches: Vec<Niche>,
    niche_id: Option<String>,
    post_mode: PostMode,
    aspect_ratio: String,
    brand_text: Entity<InputState>,
    logo_path: Entity<InputState>,
    font_px: Entity<InputState>,
    colors: Vec<Entity<InputState>>,
    /// Card font spec ("" = bundled default, `system:..`, `google:..`).
    card_font: String,
    font_picker: Entity<crate::ui::fonts::FontPicker>,
    _font_sub: Subscription,
    preview: Option<PathBuf>,
    rendering: bool,
    note: Option<SharedString>,
}

impl BrandStudio {
    pub fn new(
        db: Arc<Database>,
        data_dir: PathBuf,
        runtime: tokio::runtime::Handle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let brand_text = input("e.g. BD JOB SYNDICATE", window, cx);
        let logo_path = input("Optional: path to a PNG/SVG logo", window, cx);
        let font_px = input("52", window, cx);
        let colors = COLOR_FIELDS
            .iter()
            .map(|_| input("#rrggbb", window, cx))
            .collect();
        let font_picker = {
            let (data_dir, runtime) = (data_dir.clone(), runtime.clone());
            cx.new(|cx| {
                crate::ui::fonts::FontPicker::new(
                    data_dir,
                    runtime,
                    "Bundled (UN Bangla for Bengali, Noto for other languages)",
                    window,
                    cx,
                )
            })
        };
        let font_sub = cx.subscribe(
            &font_picker,
            |this, _, picked: &crate::ui::fonts::FontPicked, cx| {
                this.card_font = picked.0.clone();
                this.note =
                    Some("Card font changed. Click Render Preview to see it, then Save.".into());
                cx.notify();
            },
        );
        let mut this = Self {
            db,
            data_dir,
            runtime,
            card_font: String::new(),
            font_picker,
            _font_sub: font_sub,
            niches: Vec::new(),
            niche_id: None,
            post_mode: PostMode::BrandedCard,
            aspect_ratio: "1:1".to_string(),
            brand_text,
            logo_path,
            font_px,
            colors,
            preview: None,
            rendering: false,
            note: None,
        };
        this.reload(None, window, cx);
        this
    }

    /// Reloads niches and fills the form for `niche_id` (or the first niche).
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
        let Some(id) = target else {
            cx.notify();
            return;
        };
        let Ok(branding) = self.db.niche_branding(&id) else {
            return;
        };
        self.post_mode = branding.post_mode;
        self.aspect_ratio = branding.aspect_ratio.clone();
        let set = |input: &Entity<InputState>,
                   value: String,
                   window: &mut Window,
                   cx: &mut Context<Self>| {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        };
        set(&self.brand_text, branding.brand_text.clone(), window, cx);
        set(
            &self.logo_path,
            branding.logo_path.clone().unwrap_or_default(),
            window,
            cx,
        );
        set(
            &self.font_px,
            branding.title_font_base_px.to_string(),
            window,
            cx,
        );
        self.card_font = branding.font_path.clone().unwrap_or_default();
        let spec = self.card_font.clone();
        self.font_picker
            .update(cx, |picker, cx| picker.set_current(Some(&spec), cx));
        for (input, (_, get, _)) in self.colors.clone().iter().zip(COLOR_FIELDS) {
            set(input, get(&branding).to_string(), window, cx);
        }
        self.preview = None;
        self.note = None;
        cx.notify();
    }

    /// Builds branding from the form, or explains what is wrong.
    fn read_form(&self, cx: &App) -> Result<NicheBranding, String> {
        let niche_id = self.niche_id.clone().ok_or("Create a niche first.")?;
        let mut branding = self
            .db
            .niche_branding(&niche_id)
            .map_err(|e| e.to_string())?;
        branding.post_mode = self.post_mode;
        branding.aspect_ratio = self.aspect_ratio.clone();
        branding.brand_text = self.brand_text.read(cx).value().trim().to_string();
        let logo = self.logo_path.read(cx).value().trim().to_string();
        if !logo.is_empty() && !std::path::Path::new(&logo).is_file() {
            return Err(format!("Logo file not found: {logo}"));
        }
        branding.logo_path = (!logo.is_empty()).then_some(logo);
        branding.font_path = (!self.card_font.is_empty()).then(|| self.card_font.clone());
        branding.title_font_base_px = self
            .font_px
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|px| (24..=120).contains(px))
            .ok_or("Headline size must be a number from 24 to 120.")?;
        for (input, (label, _, set)) in self.colors.iter().zip(COLOR_FIELDS) {
            let value = input.read(cx).value().trim().to_string();
            if !is_hex_color(&value) {
                return Err(format!("{label} colour must look like #1e293b."));
            }
            set(&mut branding, value);
        }
        Ok(branding)
    }

    fn save(&mut self, cx: &mut Context<Self>) -> Option<NicheBranding> {
        match self.read_form(cx) {
            Ok(branding) => match self.db.save_niche_branding(&branding) {
                Ok(()) => {
                    self.note = Some("Branding saved. New posts use it right away.".into());
                    cx.notify();
                    Some(branding)
                }
                Err(error) => {
                    self.note = Some(format!("Could not save: {error}").into());
                    cx.notify();
                    None
                }
            },
            Err(message) => {
                self.note = Some(message.into());
                cx.notify();
                None
            }
        }
    }

    fn render_preview(&mut self, cx: &mut Context<Self>) {
        if self.rendering {
            return;
        }
        let branding = match self.read_form(cx) {
            Ok(b) => b,
            Err(message) => {
                self.note = Some(message.into());
                cx.notify();
                return;
            }
        };
        self.rendering = true;
        self.note = Some("Rendering preview with your local browser...".into());
        let db = self.db.clone();
        let data_dir = self.data_dir.clone();
        let runtime = self.runtime.clone();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = runtime
                .spawn(async move {
                    crate::publisher::render_brand_preview(&db, &data_dir, &branding).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.rendering = false;
                match result {
                    Ok(Ok(path)) => {
                        this.preview = Some(path);
                        this.note = Some("Preview updated (not saved yet).".into());
                    }
                    Ok(Err(error)) => this.note = Some(format!("Preview failed: {error:#}").into()),
                    Err(error) => this.note = Some(format!("Preview task failed: {error}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn choose_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose logo".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |this, window, cx| {
                    let value = path.to_string_lossy().to_string();
                    this.logo_path
                        .update(cx, |state, cx| state.set_value(value, window, cx));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

fn field_label(text: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Render for BrandStudio {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = |title: &'static str, cx: &App| crate::ui::views::section_panel(title, cx);

        if self.niches.is_empty() {
            return v_flex().child(
                panel("Brand Studio", cx)
                    .child(Label::new("Create a niche in Niches & Feeds first.")),
            );
        }

        let niche_picker =
            h_flex()
                .gap_2()
                .flex_wrap()
                .children(self.niches.iter().enumerate().map(|(ix, niche)| {
                    let id = niche.id.clone();
                    Button::new(("brand-niche", ix))
                        .small()
                        .selected(self.niche_id.as_deref() == Some(niche.id.as_str()))
                        .label(niche.name.clone())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.reload(Some(id.clone()), window, cx);
                        }))
                }));

        let post_modes = v_flex()
            .gap_1()
            .children(
                POST_MODES
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (mode, label, hint))| {
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new(("post-mode", ix))
                                    .small()
                                    .w(px(130.))
                                    .selected(self.post_mode == mode)
                                    .label(label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.post_mode = mode;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(hint),
                            )
                    }),
            );

        let aspects = h_flex()
            .gap_2()
            .children(ASPECTS.into_iter().enumerate().map(|(ix, (ratio, label))| {
                Button::new(("aspect", ix))
                    .small()
                    .selected(self.aspect_ratio == ratio)
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.aspect_ratio = ratio.to_string();
                        cx.notify();
                    }))
            }));

        let color_rows = v_flex()
            .gap_2()
            .children(
                self.colors
                    .iter()
                    .zip(COLOR_FIELDS)
                    .map(|(input, (label, _, _))| {
                        let swatch = hex_to_rgb(&input.read(cx).value())
                            .map(rgb)
                            .unwrap_or_else(|| rgb(0x808080));
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .size_6()
                                    .flex_shrink_0()
                                    .rounded(cx.theme().radius)
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(swatch),
                            )
                            .child(div().w(px(150.)).text_sm().child(label))
                            .child(div().w(px(120.)).child(Input::new(input).small()))
                    }),
            );

        let form = v_flex()
            .flex_1()
            .min_w(px(380.))
            .gap_4()
            .child(panel("Niche", cx).child(niche_picker))
            .child(panel("Post Type", cx).child(post_modes))
            .child(
                panel("Card Layout", cx)
                    .child(field_label("Size", cx))
                    .child(aspects)
                    .child(field_label("Brand name on the card", cx))
                    .child(Input::new(&self.brand_text))
                    .child(field_label("Logo", cx))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&self.logo_path)))
                            .child(
                                Button::new("choose-logo")
                                    .small()
                                    .icon(IconName::FolderOpen)
                                    .label("Choose...")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.choose_logo(window, cx)
                                    })),
                            ),
                    )
                    .child(field_label("Headline size (px)", cx))
                    .child(div().w(px(120.)).child(Input::new(&self.font_px))),
            )
            .child(
                panel("Card Font", cx)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Bengali text, including Bengali mixed with English, uses UN Bangla unless you pick another font. Type a font installed on this PC, or any Google Fonts name to download it for free."),
                    )
                    .child(self.font_picker.clone()),
            )
            .child(panel("Colours", cx).child(color_rows))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("save-branding")
                            .primary()
                            .icon(IconName::Check)
                            .label("Save Branding")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save(cx);
                            })),
                    )
                    .child(
                        Button::new("reset-branding")
                            .ghost()
                            .label("Discard Changes")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.reload(None, window, cx);
                            })),
                    ),
            );

        let preview = panel("Live Preview", cx)
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Uses your newest draft and its photo, or a sample headline."),
            )
            .child(
                h_flex().child(
                    Button::new("render-preview")
                        .small()
                        .icon(IconName::Eye)
                        .label(if self.rendering {
                            "Rendering..."
                        } else {
                            "Render Preview"
                        })
                        .disabled(self.rendering)
                        .on_click(cx.listener(|this, _, _, cx| this.render_preview(cx))),
                ),
            )
            .child(match &self.preview {
                Some(path) => img(path.clone())
                    .w_full()
                    .rounded(cx.theme().radius)
                    .into_any_element(),
                None => div()
                    .h(px(240.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_dashed()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("No preview yet")
                    .into_any_element(),
            });

        v_flex()
            .gap_3()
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
                    .gap_4()
                    .items_start()
                    .child(form)
                    .child(v_flex().w(px(420.)).flex_shrink_0().child(preview)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{hex_to_rgb, is_hex_color};

    #[test]
    fn hex_colors() {
        assert!(is_hex_color("#facc15"));
        assert!(is_hex_color("#fff"));
        assert!(!is_hex_color("facc15"));
        assert!(!is_hex_color("#ggg"));
        assert_eq!(hex_to_rgb("#fff"), Some(0xffffff));
        assert_eq!(hex_to_rgb("#0f172a"), Some(0x0f172a));
    }
}
