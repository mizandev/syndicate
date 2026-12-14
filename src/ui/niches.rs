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
    is_active: bool,
    confirm_delete: bool,
    form: Form,
    new_term: Entity<InputState>,
    /// Blocked news sites, for every niche.
    blocks: Vec<crate::domain::BlockedSource>,
    new_block: Entity<InputState>,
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
        };
        let new_term = input("e.g. \"job circular\" OR নিয়োগ");
        let new_block = input("Site to block, e.g. example.com");
        let input_subs = [&form.name, &form.keywords, &form.country, &form.tone]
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
            is_active: true,
            confirm_delete: false,
            form,
            new_term,
            blocks: Vec::new(),
            new_block,
            note: None,
            _input_subs: input_subs,
        };
        this.reload(None, window, cx);
        this
    }

    /// Reloads the blocked sites list (after a site is blocked from an article).
    pub fn reload_blocks(&mut self, cx: &mut Context<Self>) {
        self.blocks = self.db.list_blocked_sources().unwrap_or_default();
        cx.notify();
    }

    fn add_block(&mut self, everywhere: bool, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.new_block.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let niche = if everywhere {
            None
        } else {
            self.niche_id.clone()
        };
        // A web address blocks by domain; anything else (an outlet name) by name.
        let by_domain = crate::domain::site_domain(&raw).filter(|_| !raw.contains(' '));
        let result = self.db.block_source(
            niche.as_deref(),
            by_domain.as_deref(),
            by_domain.is_none().then_some(raw.as_str()),
        );
        self.note = Some(match result {
            Ok(n) => format!(
                "Blocked {raw} for {}. Took out {n} saved {}.",
                if everywhere {
                    "all niches"
                } else {
                    "this niche"
                },
                if n == 1 { "story" } else { "stories" }
            )
            .into(),
            Err(error) => format!("Could not block it: {error}").into(),
        });
        self.new_block
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.blocks = self.db.list_blocked_sources().unwrap_or_default();
        cx.emit(NichesChanged);
        cx.notify();
    }

    /// Reloads niches and opens `niche_id`, the current niche, or the first one.
    pub fn reload(
        &mut self,
        niche_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.niches = self.db.list_niches().unwrap_or_default();
        self.blocks = self.db.list_blocked_sources().unwrap_or_default();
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
            // Post options are edited on the Facebook screen; keep what is saved.
            default_hashtags: existing
                .map(|n| n.default_hashtags.clone())
                .unwrap_or_default(),
            max_hashtags: existing.map_or(5, |n| n.max_hashtags),
            source_attribution_label: existing
                .map(|n| n.source_attribution_label.clone())
                .unwrap_or_else(|| {
                    if self.target_language.starts_with("bn") {
                        "সূত্র:"
                    } else {
                        "Sources:"
                    }
                    .into()
                }),
            first_comment_sources: existing.is_none_or(|n| n.first_comment_sources),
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
            .child(
                field("Writing tone (for the AI)", &self.form.tone, cx)
                    .child(choices("pick-tone", &self.form.tone, tones, false, cx)),
            )
            .child(hint(
                "Hashtags, the source line and first-comment links are set per niche on the Facebook screen.",
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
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

        let block_row =
            |ix: usize, block: &crate::domain::BlockedSource, cx: &mut Context<Self>| {
                let id = block.id;
                h_flex()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().child(block.label()))
                    .child(
                        Button::new(("unblock-site", ix))
                            .xsmall()
                            .ghost()
                            .label("Unblock")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let _ = this.db.unblock_source(id);
                                this.blocks = this.db.list_blocked_sources().unwrap_or_default();
                                cx.emit(NichesChanged);
                                cx.notify();
                            })),
                    )
            };
        let niche_blocks: Vec<crate::domain::BlockedSource> = self
            .blocks
            .iter()
            .filter(|b| b.niche_id.is_some() && b.niche_id == self.niche_id)
            .cloned()
            .collect();
        let global_blocks: Vec<crate::domain::BlockedSource> = self
            .blocks
            .iter()
            .filter(|b| b.niche_id.is_none())
            .cloned()
            .collect();
        let blocked = panel("Blocked News Sites", cx)
            .child(hint(
                "Stories from these sites are skipped. Block a site here, or with Block Site on an article.",
                cx,
            ))
            .child(Input::new(&self.new_block).small())
            .child(
                h_flex()
                    .gap_2()
                    .when(editing, |this| {
                        this.child(
                            Button::new("block-site-niche")
                                .xsmall()
                                .label("Block for This Niche")
                                .on_click(cx.listener(|this, _, window, cx| this.add_block(false, window, cx))),
                        )
                    })
                    .child(
                        Button::new("block-site-all")
                            .xsmall()
                            .label("Block for All Niches")
                            .on_click(cx.listener(|this, _, window, cx| this.add_block(true, window, cx))),
                    ),
            )
            .when(editing, |this| {
                this.child(div().pt_1().text_xs().font_semibold().child("This niche"))
                    .when(niche_blocks.is_empty(), |this| this.child(hint("None.", cx)))
                    .children(
                        niche_blocks
                            .iter()
                            .enumerate()
                            .map(|(ix, b)| block_row(ix, b, cx))
                            .collect::<Vec<_>>(),
                    )
            })
            .child(div().pt_1().text_xs().font_semibold().child("All niches"))
            .when(global_blocks.is_empty(), |this| this.child(hint("None.", cx)))
            .children(
                global_blocks
                    .iter()
                    .enumerate()
                    .map(|(ix, b)| block_row(1000 + ix, b, cx))
                    .collect::<Vec<_>>(),
            );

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
                    .child(
                        v_flex()
                            .w(px(380.))
                            .flex_shrink_0()
                            .gap_3()
                            .child(terms)
                            .child(blocked),
                    ),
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
