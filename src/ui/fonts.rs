//! Fonts in the app UI: registering bundled and downloaded fonts, using the chosen
//! Bengali font for Bengali content, and a picker for installed or Google Fonts.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use gpui_kit::base::{Disableable, Selectable, StyledExt};
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::fonts::{DEFAULT_BENGALI_FONT, FontSpec};

/// Body font of the app UI: sturdy and readable at small sizes.
pub const UI_FONT: &str = "Archivo";
/// Poster font for page titles, section titles and big numbers.
pub const DISPLAY_FONT: &str = "Anton";

/// The font family used for Bengali text inside the app.
pub struct ContentFonts {
    pub bengali: SharedString,
}

impl Global for ContentFonts {}

/// Registers UN Bangla and every downloaded Google Font with the UI text system, and sets
/// the Bengali UI font from its saved spec.
pub fn init(data_dir: &Path, bengali_spec: Option<&str>, cx: &mut App) {
    let mut fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/Anton-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Archivo-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Archivo-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Archivo-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Archivo-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/UNBangla-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/UNBangla-Bold.ttf")),
    ];
    for path in crate::fonts::all_downloaded_fonts(data_dir) {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts.push(Cow::Owned(bytes));
        }
    }
    match cx.text_system().add_fonts(fonts) {
        Ok(()) => {
            gpui_kit::component::Theme::update(cx, |theme| theme.font_family = UI_FONT.into());
        }
        Err(error) => tracing::warn!(%error, "could not register bundled fonts"),
    }
    set_bengali_font(bengali_spec, cx);
}

pub fn set_bengali_font(spec: Option<&str>, cx: &mut App) {
    let family = FontSpec::parse(spec)
        .family()
        .map(str::to_string)
        .unwrap_or_else(|| DEFAULT_BENGALI_FONT.to_string());
    cx.set_global(ContentFonts {
        bengali: family.into(),
    });
}

/// The Bengali UI font when `text` contains Bengali, else `None` (keep the UI font).
pub fn font_for(text: &str, cx: &App) -> Option<SharedString> {
    has_bengali(text).then(|| bengali_font(cx))
}

pub fn bengali_font(cx: &App) -> SharedString {
    cx.try_global::<ContentFonts>()
        .map(|f| f.bengali.clone())
        .unwrap_or_else(|| DEFAULT_BENGALI_FONT.into())
}

pub fn has_bengali(text: &str) -> bool {
    text.chars().any(|c| ('\u{0980}'..='\u{09FF}').contains(&c))
}

/// Weight for Bengali body text. UN Bangla Regular has hairline strokes that look faint on
/// screen at UI sizes, so body text uses the bold face (the closest match to this weight).
pub const BENGALI_BODY_WEIGHT: FontWeight = FontWeight::SEMIBOLD;

/// Text that switches to the Bengali font (and a heavier weight) when it contains Bengali.
/// Callers that set their own weight afterwards (headlines) keep theirs.
pub fn content_text(text: impl Into<SharedString>, cx: &App) -> Div {
    let text: SharedString = text.into();
    div()
        .when_some(font_for(&text, cx), |d, f| {
            d.font_family(f).font_weight(BENGALI_BODY_WEIGHT)
        })
        .child(text)
}

/// A title in the poster font. Anton has one weight and reads best in capitals.
pub fn display_text(text: &str) -> Div {
    div()
        .font_family(DISPLAY_FONT)
        .font_weight(FontWeight::NORMAL)
        .child(text.to_uppercase())
}

/// Registers newly downloaded font files with the UI.
pub fn register_files(files: &[PathBuf], cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = files
        .iter()
        .filter_map(|p| std::fs::read(p).ok())
        .map(Cow::Owned)
        .collect();
    if !fonts.is_empty()
        && let Err(error) = cx.text_system().add_fonts(fonts)
    {
        tracing::warn!(%error, "could not register downloaded fonts");
    }
}

/// Emitted with the chosen spec (`""`, `system:Name` or `google:Name`).
pub struct FontPicked(pub String);

pub struct FontPicker {
    data_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    default_label: &'static str,
    current: FontSpec,
    query: Entity<InputState>,
    installed: Vec<String>,
    downloading: bool,
    note: Option<SharedString>,
    _sub: Subscription,
}

impl EventEmitter<FontPicked> for FontPicker {}

impl FontPicker {
    pub fn new(
        data_dir: PathBuf,
        runtime: tokio::runtime::Handle,
        default_label: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Font name, e.g. Hind Siliguri or Nirmala UI")
        });
        let sub = cx.subscribe(&query, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut installed = cx.text_system().all_font_names();
        installed.retain(|n| !n.starts_with('.'));
        installed.sort_by_key(|n| n.to_lowercase());
        installed.dedup();
        Self {
            data_dir,
            runtime,
            default_label,
            current: FontSpec::Default,
            query,
            installed,
            downloading: false,
            note: None,
            _sub: sub,
        }
    }

    /// Shows the saved choice without emitting an event.
    pub fn set_current(&mut self, spec: Option<&str>, cx: &mut Context<Self>) {
        self.current = FontSpec::parse(spec);
        self.note = None;
        cx.notify();
    }

    fn typed(&self, cx: &App) -> String {
        self.query.read(cx).value().trim().to_string()
    }

    fn pick(&mut self, spec: FontSpec, note: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.current = spec.clone();
        self.note = Some(note.into());
        cx.emit(FontPicked(spec.to_spec()));
        cx.notify();
    }

    fn use_installed(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        match self
            .installed
            .iter()
            .find(|n| n.eq_ignore_ascii_case(&typed))
        {
            Some(name) => {
                let name = name.clone();
                self.pick(FontSpec::System(name.clone()), format!("Using {name}."), cx);
            }
            None => {
                self.note = Some(
                    format!("\"{typed}\" isn't installed on this PC. Pick one from the list, or download it from Google Fonts.")
                        .into(),
                );
                cx.notify();
            }
        }
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        let family = self.typed(cx);
        if !crate::fonts::valid_google_family(&family) {
            self.note = Some("Type a Google Fonts name, for example Hind Siliguri.".into());
            cx.notify();
            return;
        }
        self.downloading = true;
        self.note = Some(format!("Downloading {family} from Google Fonts...").into());
        cx.notify();
        let (data_dir, runtime) = (self.data_dir.clone(), self.runtime.clone());
        cx.spawn(async move |this, cx| {
            let name = family.clone();
            let result = runtime
                .spawn(async move { crate::fonts::download_google_font(&name, &data_dir).await })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.downloading = false;
                match result {
                    Ok(Ok(files)) => {
                        register_files(&files, cx);
                        this.pick(
                            FontSpec::Google(family.clone()),
                            format!(
                                "Downloaded {family} ({} weights) and switched to it.",
                                files.len()
                            ),
                            cx,
                        );
                    }
                    Ok(Err(error)) => this.note = Some(format!("{error:#}").into()),
                    Err(error) => this.note = Some(format!("Download task failed: {error}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for FontPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.typed(cx).to_lowercase();
        let suggestions: Vec<String> = if typed.len() < 2 {
            Vec::new()
        } else {
            self.installed
                .iter()
                .filter(|n| n.to_lowercase().contains(&typed))
                .take(8)
                .cloned()
                .collect()
        };
        let current_family = self.current.family().map(str::to_string);

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Now using:"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .when_some(current_family.clone(), |d, f| d.font_family(f))
                            .child(self.current.describe(self.default_label)),
                    ),
            )
            .child(Input::new(&self.query).small())
            .when(!suggestions.is_empty(), |this| {
                this.child(h_flex().gap_1().flex_wrap().children(
                    suggestions.into_iter().enumerate().map(|(ix, name)| {
                        let pick = name.clone();
                        Button::new(("font-suggestion", ix))
                            .xsmall()
                            .ghost()
                            .selected(current_family.as_deref() == Some(name.as_str()))
                            .label(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let spec = FontSpec::System(pick.clone());
                                this.pick(spec, format!("Using {pick}."), cx);
                            }))
                    }),
                ))
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("font-use-installed")
                            .xsmall()
                            .icon(IconName::Check)
                            .label("Use Installed Font")
                            .on_click(cx.listener(|this, _, _, cx| this.use_installed(cx))),
                    )
                    .child(
                        Button::new("font-download")
                            .xsmall()
                            .icon(IconName::Globe)
                            .label(if self.downloading {
                                "Downloading..."
                            } else {
                                "Get from Google Fonts"
                            })
                            .disabled(self.downloading)
                            .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                    )
                    .child(
                        Button::new("font-default")
                            .xsmall()
                            .ghost()
                            .label("Use Default")
                            .disabled(self.current == FontSpec::Default)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let label = this.default_label;
                                this.pick(FontSpec::Default, format!("Back to {label}."), cx);
                            })),
                    ),
            )
            .when_some(self.note.clone(), |this, note| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(note),
                )
            })
    }
}
