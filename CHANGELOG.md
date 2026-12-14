# Changelog

All notable changes to Syndicate. Dates are when the work landed locally.

## Unreleased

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
