//! Niche editor: create, edit and delete niches, pick their posting and search
//! languages, and manage each niche's Google News search terms and their translations.

use std::collections::HashMap;
use std::sync::Arc;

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

use crate::db::Database;
use crate::domain::{Niche, NicheSearchTerm, TERM_LANGUAGE_GUESS, TERM_LANGUAGE_USER};
use crate::i18n::{self, COMMON_LANGUAGES, LANGUAGES, Language};

/// Emitted after niches or search terms change, so the rest of the app can refresh.
pub struct NichesChanged;

/// What the editor needs to translate search terms as soon as they are added.
#[derive(Clone)]
pub struct TermAi {
    pub pool: Arc<crate::ai::AccountPool>,
    pub master_key: Arc<String>,
    pub runtime: tokio::runtime::Handle,
}

/// The common languages, then any chosen ones further down the list, or every language
/// when `all` is set.
fn visible_languages(all: bool, chosen: &[String], fetchable_only: bool) -> Vec<&'static Language> {
    LANGUAGES
        .iter()
        .filter(|l| !fetchable_only || i18n::can_fetch(l.code))
        .enumerate()
        .filter(|(ix, l)| all || *ix < COMMON_LANGUAGES || chosen.iter().any(|c| c == l.code))
        .map(|(_, l)| l)
        .collect()
}

/// A language's chip label: English name and native name, except for right-to-left
/// names, which GPUI would draw reversed (it has no bidi layout).
fn language_label(lang: &Language) -> String {
    if lang.rtl || lang.native == lang.name {
        lang.name.to_string()
    } else {
        format!("{} · {}", lang.name, lang.native)
    }
}

/// Splits comma or newline separated text into trimmed, non-empty, unique items.
pub fn split_list(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in raw
        .split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(item)) {
            out.push(item.to_string());
        }
    }
    out
}

/// Hashtags as `#Tag`, accepting spaces or commas and with or without `#`.
pub fn parse_hashtags(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in raw
        .split([',', ' ', '\n'])
        .map(|t| t.trim().trim_start_matches('#'))
        .filter(|t| !t.is_empty())
    {
        let tag = format!("#{tag}");
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&tag)) {
            out.push(tag);
        }
    }
    out
}

/// URL-safe slug; falls back to a short random id for names with no ASCII letters.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() {
        uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
    } else {
        slug
    }
}

struct Form {
    name: Entity<InputState>,
    description: Entity<InputState>,
    keywords: Entity<InputState>,
    country: Entity<InputState>,
    tone: Entity<InputState>,
    hashtags: Entity<InputState>,
    max_hashtags: Entity<InputState>,
    source_label: Entity<InputState>,
}

pub struct NicheEditor {
    db: Arc<Database>,
    ai: TermAi,
    niches: Vec<Niche>,
    terms: Vec<NicheSearchTerm>,
    /// Translations of each term, by term id.
    translations: HashMap<i64, Vec<(String, String)>>,
    /// The term whose language list is open.
    language_picker: Option<i64>,
    translating: bool,
    search_other_languages: bool,
    all_post_languages: bool,
    all_search_languages: bool,
    /// `None` while creating a new niche.
    niche_id: Option<String>,
    target_language: String,
    fetch_languages: Vec<String>,
    first_comment_sources: bool,
    is_active: bool,
    confirm_delete: bool,
    form: Form,
    new_term: Entity<InputState>,
    note: Option<SharedString>,
    /// Redraw while typing, so quick-pick chips and hashtag ideas follow the fields.
    _input_subs: Vec<Subscription>,
}

impl EventEmitter<NichesChanged> for NicheEditor {}

impl NicheEditor {
    pub fn new(db: Arc<Database>, ai: TermAi, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |placeholder: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let form = Form {
            name: input("e.g. BD Job Syndicate"),
            description: input("What this Page posts about (optional)"),
            keywords: input("Comma separated, e.g. job circular, recruitment, নিয়োগ"),
            country: input("BD"),
            tone: input("e.g. clear and factual"),
            hashtags: input("#Jobs #Bangladesh"),
            max_hashtags: input("5"),
            source_label: input("Source:"),
        };
        let new_term = input("e.g. \"job circular\" OR নিয়োগ");
        let input_subs = [
            &form.name,
            &form.keywords,
            &form.country,
            &form.tone,
            &form.hashtags,
            &form.max_hashtags,
            &form.source_label,
        ]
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
            ai,
            niches: Vec::new(),
            terms: Vec::new(),
            translations: HashMap::new(),
            language_picker: None,
            translating: false,
            search_other_languages: false,
            all_post_languages: false,
            all_search_languages: false,
            niche_id: None,
            target_language: "en".into(),
            fetch_languages: Vec::new(),
            first_comment_sources: true,
            is_active: true,
            confirm_delete: false,
            form,
            new_term,
            note: None,
            _input_subs: input_subs,
        };
        this.reload(None, window, cx);
        this
    }

    /// Reloads niches and opens `niche_id`, the current niche, or the first one.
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
        match target.and_then(|id| self.niches.iter().find(|n| n.id == id).cloned()) {
            Some(niche) => self.fill(&niche, window, cx),
            None => self.start_new(window, cx),
        }
    }

    fn fill(&mut self, niche: &Niche, window: &mut Window, cx: &mut Context<Self>) {
        self.niche_id = Some(niche.id.clone());
        self.target_language = niche.target_language.clone();
        self.fetch_languages = niche.fetch_languages.clone();
        self.search_other_languages = niche.search_other_languages;
        self.language_picker = None;
        self.first_comment_sources = niche.first_comment_sources;
        self.is_active = niche.is_active;
        self.confirm_delete = false;
        let values = [
            (&self.form.name, niche.name.clone()),
            (
                &self.form.description,
                niche.description.clone().unwrap_or_default(),
            ),
            (&self.form.keywords, niche.topic_keywords.join(", ")),
            (&self.form.country, niche.target_country.clone()),
            (&self.form.tone, niche.tone_style.clone()),
            (&self.form.hashtags, niche.default_hashtags.join(" ")),
            (&self.form.max_hashtags, niche.max_hashtags.to_string()),
            (
                &self.form.source_label,
                niche.source_attribution_label.clone(),
            ),
        ];
        for (input, value) in values {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
        self.load_terms();
        // Terms added elsewhere (or while offline) get their translations now.
        if self.missing_translations() {
            self.translate(false, cx);
        }
        cx.notify();
    }

    /// Whether an active term of the open niche lacks a translation it should have.
    fn missing_translations(&self) -> bool {
        let targets = self.translation_languages();
        self.terms.iter().filter(|t| t.is_active).any(|term| {
            let own = term.language.as_deref().unwrap_or("");
            let have = self.translations.get(&term.id);
            targets
                .iter()
                .any(|code| code != own && !have.is_some_and(|h| h.iter().any(|(l, _)| l == code)))
        })
    }

    /// Reads the open niche's terms and their translations again.
    fn load_terms(&mut self) {
        self.terms = match &self.niche_id {
            Some(id) => self.db.list_search_terms(id).unwrap_or_default(),
            None => Vec::new(),
        };
        self.translations = self
            .terms
            .iter()
            .map(|t| {
                (
                    t.id,
                    self.db.search_term_translations(t.id).unwrap_or_default(),
                )
            })
            .collect();
    }

    /// Works out term languages and fills in missing translations for the open niche in
    /// the background. `fresh` forgets the saved translations first.
    fn translate(&mut self, fresh: bool, cx: &mut Context<Self>) {
        let Some(niche_id) = self.niche_id.clone() else {
            return;
        };
        if self.translating {
            return;
        }
        if fresh && let Err(error) = self.db.clear_niche_translations(&niche_id) {
            self.note = Some(format!("Could not clear the translations: {error}").into());
        }
        self.translating = true;
        cx.notify();
        let (db, ai) = (self.db.clone(), self.ai.clone());
        cx.spawn(async move |this, cx| {
            let id = niche_id.clone();
            let result = ai
                .runtime
                .spawn(async move {
                    crate::ai::prepare_search_terms(
                        &db,
                        &ai.pool,
                        Some(ai.master_key.as_str()),
                        Some(&id),
                    )
                    .await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.translating = false;
                if this.niche_id.as_deref() == Some(niche_id.as_str()) {
                    this.load_terms();
                }
                match result {
                    Ok(Ok(report)) if report.failed > 0 => {
                        this.note = Some(
                            format!(
                                "Could not translate the search terms: {}",
                                report.last_error.unwrap_or_default()
                            )
                            .into(),
                        );
                    }
                    Ok(Ok(report)) if report.translations > 0 || fresh => {
                        this.note = Some(
                            format!(
                                "Search terms translated ({} translations).",
                                report.translations
                            )
                            .into(),
                        );
                    }
                    Ok(Ok(_)) => {}
                    Ok(Err(error)) => {
                        this.note =
                            Some(format!("Could not translate the search terms: {error}").into())
                    }
                    Err(error) => this.note = Some(format!("Translation stopped: {error}").into()),
                }
                cx.emit(NichesChanged);
                cx.notify();
            });
        })
        .detach();
    }

    /// Records the language the user says a term is written in.
    fn set_term_language(&mut self, term_id: i64, code: &str, cx: &mut Context<Self>) {
        self.language_picker = None;
        if let Err(error) = self
            .db
            .set_search_term_language(term_id, code, TERM_LANGUAGE_USER)
        {
            self.note = Some(format!("Could not change the language: {error}").into());
        }
        self.load_terms();
        cx.emit(NichesChanged);
        self.translate(false, cx);
        cx.notify();
    }

    fn start_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.niche_id = None;
        self.target_language = "en".into();
        self.fetch_languages = Vec::new();
        self.search_other_languages = false;
        self.language_picker = None;
        self.first_comment_sources = true;
        self.is_active = true;
        self.confirm_delete = false;
        self.terms.clear();
        self.translations.clear();
        let values = [
            (&self.form.name, ""),
            (&self.form.description, ""),
            (&self.form.keywords, ""),
            (&self.form.country, "US"),
            (&self.form.tone, "clear and factual"),
            (&self.form.hashtags, ""),
            (&self.form.max_hashtags, "5"),
            (&self.form.source_label, "Source:"),
        ];
        for (input, value) in values {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
        cx.notify();
    }

    fn text(&self, input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().trim().to_string()
    }

    fn read_form(&self, cx: &App) -> Result<Niche, String> {
        let name = self.text(&self.form.name, cx);
        if name.is_empty() {
            return Err("Give the niche a name.".into());
        }
        let country = self.text(&self.form.country, cx).to_ascii_uppercase();
        if country.len() != 2 || !country.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err("Country must be a two-letter code such as BD, IN or US.".into());
        }
        let max_hashtags = self
            .text(&self.form.max_hashtags, cx)
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= 30)
            .ok_or("Max hashtags must be a number from 0 to 30.")?;
        let existing = self
            .niche_id
            .as_ref()
            .and_then(|id| self.niches.iter().find(|n| &n.id == id));
        let slug = existing
            .map(|n| n.slug.clone())
            .unwrap_or_else(|| unique_slug(&slugify(&name), &self.niches));
        let description = self.text(&self.form.description, cx);
        Ok(Niche {
            id: existing
                .map(|n| n.id.clone())
                .unwrap_or_else(|| format!("niche-{slug}")),
            name,
            slug,
            description: (!description.is_empty()).then_some(description),
            topic_keywords: split_list(&self.text(&self.form.keywords, cx)),
            target_language: self.target_language.clone(),
            target_country: country,
            fetch_languages: self.fetch_languages.clone(),
            search_other_languages: self.search_other_languages,
            tone_style: self.text(&self.form.tone, cx),
            default_hashtags: parse_hashtags(&self.text(&self.form.hashtags, cx)),
            max_hashtags,
            source_attribution_label: self.text(&self.form.source_label, cx),
            first_comment_sources: self.first_comment_sources,
            is_active: self.is_active,
        })
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let niche = match self.read_form(cx) {
            Ok(niche) => niche,
            Err(message) => {
                self.note = Some(message.into());
                cx.notify();
                return;
            }
        };
        let created = self.niche_id.is_none();
        match self.db.save_niche(&niche) {
            Ok(()) => {
                self.note = Some(
                    if created {
                        "Niche created. Add a search term so it starts finding stories."
                    } else {
                        "Niche saved."
                    }
                    .into(),
                );
                self.reload(Some(niche.id), window, cx);
                cx.emit(NichesChanged);
                // Newly chosen languages get their translations now, not at the next search.
                self.translate(false, cx);
            }
            Err(error) => {
                self.note = Some(format!("Could not save the niche: {error}").into());
                cx.notify();
            }
        }
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.niche_id.clone() else {
            return;
        };
        if !self.confirm_delete {
            self.confirm_delete = true;
            self.note = Some(
                "Click Delete again to remove this niche, its search terms and branding. Saved articles stay."
                    .into(),
            );
            cx.notify();
            return;
        }
        match self.db.delete_niche(&id) {
            Ok(_) => {
                self.note = Some("Niche deleted.".into());
                self.niche_id = None;
                self.reload(None, window, cx);
                cx.emit(NichesChanged);
            }
            Err(error) => {
                self.note = Some(format!("Could not delete the niche: {error}").into());
                cx.notify();
            }
        }
    }

    fn add_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(niche_id) = self.niche_id.clone() else {
            self.note = Some("Save the niche first, then add search terms.".into());
            cx.notify();
            return;
        };
        let term = self.text(&self.new_term, cx);
        if term.is_empty() {
            self.note = Some("Type a search term first.".into());
            cx.notify();
            return;
        }
        let hints: Vec<&str> = std::iter::once(self.target_language.as_str())
            .chain(self.fetch_languages.iter().map(String::as_str))
            .collect();
        let language = i18n::guess_language(&term, &hints).0.to_string();
        let record = NicheSearchTerm {
            id: 0,
            niche_id: niche_id.clone(),
            term,
            language: Some(language),
            language_set_by: TERM_LANGUAGE_GUESS.into(),
            is_active: true,
            poll_interval_minutes: 30,
            created_at: String::new(),
            updated_at: String::new(),
        };
        match self.db.save_search_term(&record) {
            Ok(_) => {
                self.new_term
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.load_terms();
                self.note = Some("Search term added.".into());
                cx.emit(NichesChanged);
                self.translate(false, cx);
            }
            Err(error) => self.note = Some(format!("Could not add the term: {error}").into()),
        }
        cx.notify();
    }

    fn update_term(&mut self, term_id: i64, remove: bool, active: bool, cx: &mut Context<Self>) {
        let result = if remove {
            self.db.delete_search_term(term_id)
        } else {
            self.db.set_search_term_active(term_id, active)
        };
        if let Err(error) = result {
            self.note = Some(format!("Could not update the term: {error}").into());
        }
        self.load_terms();
        cx.emit(NichesChanged);
        cx.notify();
    }

    /// Languages the open niche's terms are translated into ("Also search in" chips, or
    /// the posting language when none are picked). Empty when the switch is off.
    fn translation_languages(&self) -> Vec<String> {
        if !self.search_other_languages {
            return Vec::new();
        }
        i18n::effective_fetch_languages(&self.fetch_languages, &self.target_language)
    }

    /// Plain-language summary of where this niche will search.
    fn search_summary(&self, cx: &App) -> String {
        let country = self.text(&self.form.country, cx);
        let own = "Each term is searched in the language it is written in";
        if !self.search_other_languages {
            return format!("{own}, and nowhere else.");
        }
        let langs = self.translation_languages();
        if langs.is_empty() {
            return "Pick at least one language that Google News covers to translate terms into."
                .into();
        }
        let parts: Vec<String> = langs
            .iter()
            .filter_map(|code| {
                i18n::news_edition(code, &country)
                    .map(|e| format!("{} ({} edition)", i18n::language_name(code), e.gl))
            })
            .collect();
        format!("{own}, and translated into {}.", parts.join(", "))
    }
}

fn unique_slug(base: &str, niches: &[Niche]) -> String {
    let mut slug = base.to_string();
    let mut n = 2;
    while niches.iter().any(|x| x.slug == slug) {
        slug = format!("{base}-{n}");
        n += 1;
    }
    slug
}

fn label(text: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for NicheEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = |title: &'static str, cx: &App| crate::ui::views::section_panel(title, cx);
        let editing = self.niche_id.is_some();

        let picker = h_flex()
            .gap_2()
            .flex_wrap()
            .children(self.niches.iter().enumerate().map(|(ix, niche)| {
                let id = niche.id.clone();
                Button::new(("niche-pick", ix))
                    .small()
                    .selected(self.niche_id.as_deref() == Some(niche.id.as_str()))
                    .label(if niche.is_active {
                        niche.name.clone()
                    } else {
                        format!("{} (paused)", niche.name)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.note = None;
                        this.reload(Some(id.clone()), window, cx);
                    }))
            }))
            .child(
                Button::new("niche-new")
                    .small()
                    .ghost()
                    .icon(IconName::Plus)
                    .label("New Niche")
                    .selected(!editing)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.note = None;
                        this.start_new(window, cx);
                    })),
            );

        let more_toggle = |id: &'static str, all: bool| {
            Button::new(id).xsmall().ghost().label(if all {
                "Fewer languages"
            } else {
                "More languages"
            })
        };
        let posting_chosen = vec![self.target_language.clone()];
        let posting_languages = h_flex()
            .gap_1()
            .flex_wrap()
            .children(
                visible_languages(self.all_post_languages, &posting_chosen, false)
                    .into_iter()
                    .enumerate()
                    .map(|(ix, lang)| {
                        let code = lang.code;
                        Button::new(("post-lang", ix))
                            .xsmall()
                            .selected(
                                i18n::language(&self.target_language).map(|l| l.code) == Some(code),
                            )
                            .label(language_label(lang))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.target_language = code.to_string();
                                cx.notify();
                            }))
                    }),
            )
            .child(
                more_toggle("post-lang-more", self.all_post_languages).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.all_post_languages = !this.all_post_languages;
                        cx.notify();
                    },
                )),
            );

        let fetch_languages = h_flex()
            .gap_1()
            .flex_wrap()
            .children(
                visible_languages(self.all_search_languages, &self.fetch_languages, true)
                    .into_iter()
                    .enumerate()
                    .map(|(ix, lang)| {
                        let code = lang.code;
                        let on = self.fetch_languages.iter().any(|c| c == code);
                        Button::new(("fetch-lang", ix))
                            .xsmall()
                            .selected(on)
                            .when(on, |b| b.icon(IconName::Check))
                            .label(lang.name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(pos) =
                                    this.fetch_languages.iter().position(|c| c == code)
                                {
                                    this.fetch_languages.remove(pos);
                                } else {
                                    this.fetch_languages.push(code.to_string());
                                }
                                cx.notify();
                            }))
                    }),
            )
            .child(
                more_toggle("fetch-lang-more", self.all_search_languages).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.all_search_languages = !this.all_search_languages;
                        cx.notify();
                    },
                )),
            );
        let two_col = |left: Div, right: Div| {
            h_flex()
                .gap_3()
                .items_start()
                .child(left.flex_1())
                .child(right.flex_1())
        };
        let field = |title: &'static str, input: &Entity<InputState>, cx: &App| {
            v_flex()
                .gap_1()
                .child(label(title, cx))
                .child(Input::new(input))
        };

        let toggle = |id: &'static str, on: bool, text: &'static str| {
            Button::new(id)
                .small()
                .selected(on)
                .icon(if on { IconName::Check } else { IconName::Minus })
                .label(text)
        };

        // One-click choices under a field. `append` adds to what is there (hashtags).
        let choices = |id: &'static str,
                       input: &Entity<InputState>,
                       options: Vec<(String, String)>,
                       append: bool,
                       cx: &mut Context<Self>| {
            let current = input.read(cx).value().to_string();
            h_flex()
                .gap_1()
                .flex_wrap()
                .children(options.into_iter().enumerate().map(|(ix, (text, value))| {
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
                        .label(text)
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

        let mut countries: Vec<(String, String)> =
            crate::i18n::edition_countries(&self.target_language)
                .into_iter()
                .chain([
                    ("BD", "Bangladesh"),
                    ("IN", "India"),
                    ("US", "United States"),
                    ("GB", "United Kingdom"),
                ])
                .map(|(code, name)| (format!("{name} ({code})"), code.to_string()))
                .collect();
        countries.dedup_by(|a, b| a.1 == b.1);
        let mut seen = std::collections::HashSet::new();
        countries.retain(|c| seen.insert(c.1.clone()));
        let tones: Vec<(String, String)> = [
            "clear and factual",
            "urgent and direct",
            "bold, standing against injustice",
            "warm and helpful",
            "neutral news style",
        ]
        .iter()
        .map(|t| (t.to_string(), t.to_string()))
        .collect();
        let source_labels: Vec<(String, String)> = if self.target_language.starts_with("bn") {
            vec!["সূত্র:", "তথ্যসূত্র:", "Sources:"]
        } else {
            vec!["Sources:", "Source:", "Via"]
        }
        .into_iter()
        .map(|t| (t.to_string(), t.to_string()))
        .collect();
        let max_tags: Vec<(String, String)> = ["0", "3", "5", "8"]
            .iter()
            .map(|n| (n.to_string(), n.to_string()))
            .collect();
        // Hashtag ideas from the name and keywords: "job circular" becomes #JobCircular.
        let tag_ideas: Vec<(String, String)> = {
            let name = self.form.name.read(cx).value().to_string();
            let keywords = self.form.keywords.read(cx).value().to_string();
            let mut tags: Vec<String> = Vec::new();
            for phrase in std::iter::once(name.as_str()).chain(keywords.split([',', '،', ';'])) {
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
                if tag.chars().count() >= 2 && !tags.contains(&format!("#{tag}")) {
                    tags.push(format!("#{tag}"));
                }
            }
            tags.into_iter().take(6).map(|t| (t.clone(), t)).collect()
        };

        let details = panel(if editing { "Niche Details" } else { "New Niche" }, cx)
            .child(two_col(
                field("Name", &self.form.name, cx),
                field("Country (two letters)", &self.form.country, cx)
                    .child(choices("pick-country", &self.form.country, countries, false, cx)),
            ))
            .child(field("Description", &self.form.description, cx))
            .child(field("Topic keywords", &self.form.keywords, cx))
            .child(hint(
                "New stories must mention at least one keyword (in the headline or opening) to be kept, because Google News also returns loosely related stories. Keywords also keep the AI on topic and help merge the same story from different outlets.",
                cx,
            ))
            .child(two_col(
                field("Writing tone", &self.form.tone, cx)
                    .child(choices("pick-tone", &self.form.tone, tones, false, cx)),
                field("Source line label", &self.form.source_label, cx)
                    .child(choices("pick-source-label", &self.form.source_label, source_labels, false, cx)),
            ))
            .child(two_col(
                field("Default hashtags", &self.form.hashtags, cx)
                    .when(!tag_ideas.is_empty(), |this| {
                        this.child(choices("pick-tag", &self.form.hashtags, tag_ideas, true, cx))
                    }),
                field("Max hashtags per post", &self.form.max_hashtags, cx)
                    .child(choices("pick-max-tags", &self.form.max_hashtags, max_tags, false, cx)),
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        toggle("toggle-first-comment", self.first_comment_sources, "Source links in first comment")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.first_comment_sources = !this.first_comment_sources;
                                cx.notify();
                            })),
                    )
                    .child(
                        toggle("toggle-niche-active", self.is_active, "Active")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.is_active = !this.is_active;
                                cx.notify();
                            })),
                    ),
            );

        let languages = panel("Languages", cx)
            .child(label("Post in", cx))
            .child(posting_languages)
            .child(label("Search", cx))
            .child(
                h_flex().child(
                    toggle(
                        "toggle-other-languages",
                        self.search_other_languages,
                        "Also search in other languages",
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.search_other_languages = !this.search_other_languages;
                        cx.notify();
                    })),
                ),
            )
            .child(hint(
                if self.search_other_languages {
                    "Each search term is translated by AI (Groq, Gemini or Cloudflare) into the languages below, and each translation is searched in that language's Google News edition. Topic keywords are translated too. With none picked, terms are translated into the posting language."
                } else {
                    "Off: each search term is searched only in the language it is written in. Turn this on to translate terms into other languages with AI and search those editions too."
                },
                cx,
            ))
            .when(self.search_other_languages, |panel| {
                panel
                    .child(label("Translate terms into", cx))
                    .child(fetch_languages)
            })
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .child(self.search_summary(cx)),
            );

        let actions = h_flex()
            .gap_2()
            .child(
                Button::new("niche-save")
                    .primary()
                    .icon(IconName::Check)
                    .label(if editing {
                        "Save Niche"
                    } else {
                        "Create Niche"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .when(editing, |row| {
                row.child(
                    Button::new("niche-discard")
                        .ghost()
                        .label("Discard Changes")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.note = None;
                            this.reload(None, window, cx);
                        })),
                )
                .child(
                    Button::new("niche-delete")
                        .danger()
                        .icon(IconName::Delete)
                        .label(if self.confirm_delete {
                            "Confirm Delete"
                        } else {
                            "Delete"
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                )
            });

        let translate_into = self.translation_languages();
        let terms = panel("Search Terms", cx)
            .child(hint(
                "Each term is searched in the language it is written in (click the language to change it). Quotes, OR and -word work like in Google.",
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.new_term)))
                    .child(
                        Button::new("term-add")
                            .small()
                            .icon(IconName::Plus)
                            .label("Add")
                            .on_click(cx.listener(|this, _, window, cx| this.add_term(window, cx))),
                    ),
            )
            .when(self.search_other_languages && !self.terms.is_empty(), |p| {
                p.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Button::new("terms-translate-again")
                                .xsmall()
                                .ghost()
                                .icon(IconName::Redo)
                                .label(if self.translating { "Translating..." } else { "Translate Again" })
                                .disabled(self.translating)
                                .on_click(cx.listener(|this, _, _, cx| this.translate(true, cx))),
                        )

                )
            })
            .children(self.terms.iter().map(|term| {
                let id = term.id;
                let active = term.is_active;
                let own = term
                    .language
                    .as_deref()
                    .and_then(i18n::language)
                    .map(|l| l.code)
                    .unwrap_or("en");
                let own_name = i18n::language_name(own);
                let translations = self.translations.get(&id).cloned().unwrap_or_default();
                let picking = self.language_picker == Some(id);
                let mut notes: Vec<String> = Vec::new();
                if !i18n::can_fetch(own) {
                    notes.push(format!(
                        "Google News has no {own_name} edition, so this term is only searched through its translations."
                    ));
                }
                if active {
                    for code in translate_into.iter().filter(|c| c.as_str() != own) {
                        let name = i18n::language_name(code);
                        let rtl = i18n::language(code).is_some_and(|l| l.rtl);
                        notes.push(match translations.iter().find(|(l, _)| l == code) {
                            // GPUI has no bidi layout, so right-to-left text would draw reversed.
                            Some(_) if rtl => format!("{name}: translated"),
                            Some((_, text)) => format!("{name}: {text}"),
                            None if self.translating => format!("{name}: translating..."),
                            None => format!("{name}: not translated yet"),
                        });
                    }
                }
                v_flex()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .when(!active, |d| d.text_color(cx.theme().muted_foreground))
                                    .child(if active {
                                        term.term.clone()
                                    } else {
                                        format!("{} (paused)", term.term)
                                    }),
                            )
                            .child(
                                Button::new(("term-language", id as usize))
                                    .xsmall()
                                    .ghost()
                                    .selected(picking)
                                    .label(own_name)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.language_picker =
                                            if picking { None } else { Some(id) };
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("term-toggle", id as usize))
                                    .xsmall()
                                    .ghost()
                                    .label(if active { "Pause" } else { "Resume" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.update_term(id, false, !active, cx)
                                    })),
                            )
                            .child(
                                Button::new(("term-remove", id as usize))
                                    .xsmall()
                                    .ghost()
                                    .icon(IconName::Delete)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.update_term(id, true, false, cx)
                                    })),
                            ),
                    )
                    .when(picking, |row| {
                        row.child(hint("Which language is this term written in?", cx)).child(
                            h_flex().gap_1().flex_wrap().children(LANGUAGES.iter().enumerate().map(
                                |(ix, lang)| {
                                    let code = lang.code;
                                    Button::new(("term-language-pick", ix))
                                        .xsmall()
                                        .selected(code == own)
                                        .label(lang.name)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_term_language(id, code, cx)
                                        }))
                                },
                            )),
                        )
                    })
                    .children(notes.into_iter().map(|n| hint(n, cx)))
            }))
            .when(editing && self.terms.is_empty(), |p| {
                p.child(hint("No search terms yet, so this niche won't find stories.", cx))
            })
            .when(!editing, |p| p.child(hint("Create the niche first.", cx)));

        v_flex()
            .gap_3()
            .child(panel("Niches", cx).child(picker))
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
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(380.))
                            .gap_3()
                            .child(details)
                            .child(languages)
                            .child(actions),
                    )
                    .child(v_flex().w(px(380.)).flex_shrink_0().child(terms)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_hashtags, slugify, split_list};

    #[test]
    fn parses_lists_and_hashtags() {
        assert_eq!(split_list("a, b,\nA , ,c"), vec!["a", "b", "c"]);
        assert_eq!(parse_hashtags("Jobs, #BD  #jobs"), vec!["#Jobs", "#BD"]);
    }

    #[test]
    fn slugs() {
        assert_eq!(slugify("BD Job  Syndicate!"), "bd-job-syndicate");
        assert_eq!(slugify("নিয়োগ").len(), 8);
    }
}
