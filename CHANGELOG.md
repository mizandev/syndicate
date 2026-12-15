# Changelog

All notable changes to Syndicate. Dates are when the work landed locally.

## Unreleased

## 0.5.0 (2026-12-15)

The first public version.

### 2026-12-15: Help, logs and releases

**Added**

- **Settings > Help and Feedback**: Report a Problem and Suggest a Feature open a GitHub form
  with the app and Windows versions filled in; Open Logs Folder shows the log files.
- Daily log files in the data folder's `logs`, kept for 14 days, with keys and tokens hidden.
- Project board, roadmap, devlog and decision records in `docs/`.
- Documentation website with search tips, questions and answers and use cases, and a form to
  share how you use Syndicate.
- Downloads on GitHub, and the `syndicates` package on crates.io.

**Fixed**

- When Facebook can't be reached, the error no longer includes the request's address, which
  could contain the Page token.

### 2026-12-15: Crate upgrades and About

**Added**

- **Settings > About Syndicate**: version, author, what the app connects to, licence and fonts.
- README: about the project, and its author. `syndicate.exe` shows its version, author and
  copyright under Properties > Details.

**Changed**

- Every direct dependency is on its latest published version. Breaking upgrades: GPUI Kit
  0.12 to 1.0, rusqlite 0.32 to 0.44, reqwest 0.12 to 0.13, aes-gcm 0.10 to 0.11, sha2 0.10
  to 0.11, rand 0.8 to 0.10, quick-xml 0.37 to 0.42, scraper 0.22 to 0.29, base64 0.22 to
  0.23, directories 5 to 6. Keys saved by earlier versions still decrypt (tested).

**Fixed**

- Feed links containing `&amp;` in an attribute are read correctly.

### 2026-12-15: Finding a niche's articles

**Added**

- Article Library: a button per niche with its story count, and **Newest** / **Newly Found**
  sorting. Stories appear while a search is still running.
- The search result names the terms Google News has no stories for.

**Fixed**

- A search reads the newest on-topic results first, not the first 20 in Google's order,
  which were often months old or off-topic.
- Topic keywords match Bengali letters typed either way (one character, or letter plus dot),
  and a phrase matches a headline that has all its words in another order.
- A story saved under its Google link is linked to other niches that find it, and a story
  taken out by one niche's site block comes back when another niche finds it.

### 2026-12-15: Screen layout, article tools, blocked sites, model choice

**Added**

- Article Library: **Copy Link**, **Copy Article** (headline, text and link), **Remove**
  (kept out of the library, drafting and later searches) and **Block Site**. More articles
  load as you scroll, instead of pages.
- Blocked news sites, per niche or for all niches, by web address (subdomains included) or
  outlet name. Searches skip them before looking up the Google News link; blocking takes
  saved stories out.
- The Facebook screen sets which niche each Page posts for, and each niche's post options
  (source line, hashtags, first-comment links). The Overview links there from a niche with
  no Page.
- AI model lists fetched with your keys: speech, image, embedding and safety models are left
  out, the best text model that answers a short test is used, and **Change Model** picks
  another. `cargo run --example ai_models` shows the lists.
- A custom OpenAI-compatible AI service (base URL, key, model), tried before local Ollama.
- The theme follows Windows light or dark until you pick one; the button cycles Auto,
  Light and Dark.

**Changed**

- "Review Gate" is now **Post Review**, and "Facebook & Settings" is split into **Facebook**
  and **Settings**.
- AI key cards say **Change or Add Key** once a key is saved.
- The empty "Configured Ingestion Sources" panel is gone; extra RSS feeds, when there are
  any, are listed as **Extra RSS Feeds**.

**Fixed**

- Headless Edge no longer prints its own errors (VBS enclave, named pipe, renderer task
  warnings) or "bytes written to file" to the console: it runs in a throwaway profile with
  its output discarded.

### 2026-12-14: Multilingual search

**Added**

- 50 languages (was 17), about 45 of them searchable in Google News: Chinese (Simplified
  and Traditional), Japanese, Korean, Thai, Vietnamese, Hebrew, Telugu, Malayalam, Gujarati,
  Punjabi, Dutch, Polish, Ukrainian and most other European languages, plus more English,
  Spanish, French, Arabic and German editions. Every edition was checked live.
- **Also search in other languages** on each niche: each search term is translated by AI
  into the chosen languages and searched in each language's Google News edition. Topic
  keywords are translated too, so the on-topic check works in every language. One AI call
  per niche covers what is missing; translations are saved and reused.
- Each search term shows the language it is written in, guessed from its alphabet and
  confirmed by the AI; click it to correct it.
- `.env` development search settings: `SYNDICATE_DEV_SEARCH_TERMS` (default
  "Job Syndicate BD"), `SYNDICATE_DEV_TOPIC_KEYWORDS`, `SYNDICATE_DEV_SEARCH_LANGUAGES`
  and `SYNDICATE_DEV_NICHE`, applied at start-up in debug builds.
- `cargo run --example search_languages` tries translation and search without touching
  the library.

**Changed**

- A search term is searched in the language it is written in, not in every search
  language untranslated. Niches that had several search languages switch the new option
  on, so they keep searching them, now with translated terms.
- A language without an edition in the niche's country uses the nearest country's
  edition (Bangladesh uses India's English edition instead of the US one).

### 2026-12-14: On-topic check

- Search Now keeps a new story only when its headline or opening mentions one of the
  niche's topic keywords. A keyword that just repeats the niche's name doesn't count, so
  niches without real keywords keep everything as before.

### 2026-12-14: Article library

**Changed**

- Story photos are shown: a thumbnail on each card and a large photo in the reader. Photos
  are saved once under `media/articles` in the data folder.
- Articles open inside their own card (click anywhere on it) instead of at the top of the
  list. Dates show in your time zone.
- The reader keeps subheadings, list items, quotes and line breaks inside paragraphs.
- Opening a headline-only or older one-block article reads the page again; **Read Again**
  does it by hand.
- Search Now no longer downloads articles it already has in full, fills in headline-only
  ones it meets again, and retries Google News link lookups once.

### 2026-12-14: Less typing, one-click keys, guided Facebook setup

**Added**

- **Get a Free Key** for Groq, Gemini and Cloudflare: opens the provider's key page in your
  browser, picks up the key when you copy it, checks it, saves it encrypted and clears the
  clipboard. Cloudflare's Account ID is looked up from the token, also for pasted keys.
- Guided Facebook setup in three steps (Page, your own Meta app, token). Copied App ID,
  App Secret and access token are picked up automatically; a user token is extended with
  your app and every Page you manage is connected with a non-expiring Page token.
- Quick-pick choices under settings (posting hours, gaps, daily cap, search interval,
  drafts per run, duplicate matching, Graph version, Ollama address), the Edge/Chrome
  found on this PC plus a file picker for the browser path, and country, tone, source
  label, max hashtags and hashtag ideas in the niche form.
- Story photo taken from the article itself (og:image only as a fallback), bylines,
  "Published/Updated" and reading-time lines trimmed, and publish dates checked against
  the publisher's own date. Bengali body text uses a heavier weight.

### 2026-12-14: Article fetching and parsing

**Changed**

- Story text now comes from whichever is more complete: the JSON-LD `articleBody` or the
  page itself, read with `dom_smoothie` (a Rust port of Mozilla Readability). Sites that
  put only a teaser in JSON-LD (Samakal, Probashir Diganta) now give the whole story.
- Paragraphs are kept, separated by blank lines, instead of one long line.
- No more stray space before punctuation after links; escaped HTML in JSON-LD is cleaned;
  outlet names are cut from headlines; page headers, footers and menus are skipped.
- Requests accept gzip, Brotli and deflate.

**Added**

- AMP fallback: when a page gives little text and links an AMP copy, the copy is used.
- `examples/article_audit.rs`: scores extraction against saved pages from 10 Bangladeshi
  news sites (pages are kept out of git). Average went from 88 to 99 out of 100; every
  site now scores 98 or more. Dhaka Post sits behind a Cloudflare bot check and is
  reported as unreachable rather than worked around.

### 2026-12-14: Licence and fonts

**Changed**

- Licence is now GPL v3 (`GPL-3.0-only`), with the full text in `LICENSE`.
- UN Bangla replaces Noto Sans Bengali as the default Bengali font, on cards and in the
  app. Bengali mixed with English uses UN Bangla for the whole headline.
- New UI type: Anton for page titles, section titles and big numbers, Archivo for
  everything else.

**Added**

- Card font per niche in Brand Studio: the bundled default, a font installed on the PC,
  or any Google Font (downloaded once, free, no key).
- Bengali font for the app in Settings, applied right away.

### 2026-12-14: UI, languages, assets and docs

**Added**

- Brand Studio: per-niche post type, card size, brand name, logo, headline size and
  colours, with a live card preview rendered by the local browser.
- Multilingual niches: a niche posts in one language and can search Google News in
  several. Seventeen languages, each mapped to Google News editions that were checked to
  return stories.
- Bundled Noto fonts (Latin, Bengali, Devanagari, Arabic, Tamil) so cards look the same on
  every PC; cards embed only the scripts they use, and Arabic-script headlines run right to
  left.
- Niche editor: create, edit and delete niches, pick languages, manage search terms.
- Searchable article library, 25 articles a page.
- Editable, validated settings for posting hours, gaps, daily cap, search interval, AI
  limits, duplicate matching and advanced options.
- Review Gate editing: change a draft's headline and caption, preview its exact card,
  approve, reject or publish.
- Overview dashboard: drafts waiting, approved, posted today, failed, a setup checklist and
  quick actions.
- App icon and logo, embedded in the exe and shown in the sidebar.
- `SYNDICATE_DATA_DIR` to run against another data folder.
- README rewrite, User Guide, Settings Reference, screenshots and this changelog.

**Fixed**

- English niches found no stories: Google News needs a regional language code such as
  `en-US`, and the app sent `en`.
- Release builds opened an empty console window next to the app.
- Long headlines overflowed the Review Gate queue.
- Arabic and Urdu language names drew backwards in the language picker.

### 2026-12-14: Echosphere features and automation

**Added**

- AI drafting pipeline that turns saved articles into Review Gate drafts.
- Free-tier cloud AI first (Groq, Gemini, Cloudflare Workers AI), local Ollama last, with
  key rotation and rate-limit cooldowns.
- AI Providers screen with an encrypted key vault.
- Cross-outlet duplicate detection with fuzzy headline matching.
- Approve, branded card and Facebook Page publishing, with sources in the first comment,
  retries and a failed state.
- Language detection and the Bengali to English to Bengali writing bridge.
- New outlets added to live posts when the same story reappears.
- In-app scheduler with posting window, minimum gap and daily cap.
- `SYNDICATE_START_ROUTE` to open a chosen screen at launch.

### Earlier

- Project scaffold, SQLite schema, vault, Google News search terms, ingestion and native
  article extraction. See `PHASE_STATUS.md` for that period.
