# Syndicate — Architecture & Migration Blueprint

> **Repository:** `c:\Users\Hello\projects\syndicate`  
> **Source Reference:** `c:\Users\Hello\projects\echosphere`  
> **Desktop Framework:** [GPUI Kit](https://gpui-kit.com/) (`gpui-kit = "0.12.0"`, Rust, GPU-accelerated native desktop UI)  
> **Operating Cost:** **\$0/month** (local-first runtime + BYO free-tier APIs / local Ollama)

---

## 1. Design Goals

**Syndicate** evolves the core content ingestion, AI transformation, visual branding, and Facebook publishing mechanics of **Echosphere** into a **cross-platform desktop application** written in **Rust** with **GPUI Kit (`gpui-kit = "0.12.0"`)**.

Core principles:
1. **Zero ongoing infrastructure cost (\$0 stack)**:
   - Local SQLite (`rusqlite` bundled) instead of Cloudflare D1.
   - Local disk media cache + direct Facebook binary multipart uploads instead of mandatory Cloudflare R2 / paid S3 hosting.
   - Direct residential `reqwest` + local headless Chromium/Edge (`msedge.exe` / `chrome.exe`) instead of Browserless or Render sidecars.
   - Free-tier multi-account LLM rotation (Groq, Google Gemini, Cloudflare Workers AI) + **local Ollama** instead of paid LLM subscriptions.
   - In-process `tokio` scheduler instead of cloud cron infrastructure.
2. **Generalized multi-niche publishing**:
   - Replaces single-region Bangladeshi news assumptions with configurable **Niche Channels** (arbitrary topics, locales, languages, editorial tones, hashtags, and post formats).
3. **First-class Facebook Page publishing**:
   - Ports and modernizes [`legacy/python/src/news_bot/publisher.py`](file:///c:/Users/Hello/projects/echosphere/legacy/python/src/news_bot/publisher.py) into native Rust (`reqwest`) with full support for token validation (`/debug_token`), single-photo binary upload, multi-photo galleries (`published=false` + `attached_media`), link posts, text posts, Graph API batching, first-comment source attribution, and transient Graph error retries.

---

## 2. Zero-Cost Stack Comparison

| Concern | Echosphere (Cloud) | Syndicate (Desktop, \$0) |
| :--- | :--- | :--- |
| **UI Layer** | React + Tailwind + Vite | **Rust + `gpui-kit` (`0.12.0`)** (`gpui_kit::component` + `gpui`) |
| **Database** | Cloudflare D1 (30 tables) | **Local SQLite (`rusqlite`, WAL, FTS5)** (13 tables) |
| **Media & Brand Assets** | Cloudflare R2 + public URLs | **Local Media Store** + direct Facebook multipart binary uploads |
| **Web Fetching & Bypass** | Direct Edge `fetch` + Browserless + Render `impers` | **Direct `reqwest`** + **local headless Edge/Chrome** fallback |
| **LLM Inference** | Groq / CF Workers AI / Gemini | **Local Ollama** + rotated free-tier keys (**Groq**, **Gemini**, **CF Workers AI**) |
| **Visual Card Rendering** | Python `html2image` (Chromium) / React preview | **Local headless Edge/Chrome screenshot** over self-contained HTML |
| **Secret Protection** | Web Crypto AES-GCM-256 (`v1-aes-gcm`) | **Rust `aes-gcm` + `sha2` (`v1-aes-gcm` compatible)** |
| **Scheduling** | Cloudflare Cron Triggers | **In-app `tokio` scheduler** |

> **Meta Graph API Note**: Meta removed third-party publishing access for **Facebook Groups** in Graph API v19+ (2024). Syndicate natively publishes to **Facebook Pages** via the official Graph API and offers fast copy-and-export helpers for manual Group sharing.

---

## 3. Code Migration Matrix (`echosphere` → `syndicate`)

| Echosphere Source | Logic Migrated | Syndicate Target |
| :--- | :--- | :--- |
| `src/ingestion/googleNewsBuilder.ts`, `queryIntentParser.ts`, `queryTranslator.ts` | Declarative Google News RSS builder (`q`, `hl`, `gl`, `ceid`, `when:`, `site:`, `-site:`, `intitle:`, `after:`, `before:`), `BD:en -> BD:bn` fallback, optional query translation | `src/ingestion/google_news.rs` |
| `src/ingestion/feedDiscovery.ts` | HTML `<link rel="alternate">` extraction + common RSS/Atom path probing | `src/ingestion/discovery.rs` |
| `src/fetcher/urlResolver.ts` | Google News `<c-wiz data-p>` parsing + `batchexecute` (`Fbv4je`) origin URL resolution | `src/fetcher/url_resolver.rs` |
| `src/fetcher/webFetcher.ts` | Browser header profile + WAF signature detection (`isWafChallenge`) + fallback chain | `src/fetcher/web_fetcher.rs` |
| `src/parser/{rssParser,titleCleaner,listingParser,pageParser}.ts` | RSS/Atom XML parsing, placeholder filtering (`news:unfepa`), outlet suffix stripping, JSON-LD & body/OG image extraction | `src/parser/` |
| `src/utils/imageInspector.ts` | Binary header dimension checks (PNG, JPEG, GIF, WebP) + editorial quality thresholds | `src/media/inspector.rs` |
| `src/utils/crypto.ts` | `v1-aes-gcm` DEK/KEK envelope encryption + SHA-256 hex hashing | `src/crypto/envelope.rs` |
| `src/ai/{accountPool,openAiClient,taskRunner,articleRewriter,captionGenerator,promptTemplates,languageDetector}.ts` | Multi-account pool, HTTP 429 cooldowns, `primary -> fallback -> fallback2`, structured JSON rewrite, thin-source guard (`<200` chars), `<untrusted_source_article>` encapsulation | `src/ai/` |
| `legacy/python/src/news_bot/branding.py` & `SocialCardPreview.tsx` | 3-grid visual card (`1:1`, `4:5`, `16:9`) rendered via local headless Chromium/Edge | `src/renderer/card.rs` |
| `legacy/python/src/news_bot/publisher.py` | Graph API v26 publishing (photo, gallery, link, text, batch, first comment, `debug_token`, retry codes `{1,2,4,17,32,341,368,613}`) | `src/publisher/facebook.rs` |
| `docs/artifacts/db_redesign/cloudflare_d1_schema_v5_0_full.sql` | Relational model for settings, secrets, prompts, sources, canonical items, drafts, pages, delivery logs, API telemetry | `migrations/0001_init.sql` |

---

## 4. Target Crate Layout (`c:\Users\Hello\projects\syndicate`)

```text
syndicate/
├── Cargo.toml, build.rs         # build.rs embeds the Windows icon (resource 1)
├── README.md, CHANGELOG.md, AGENTS.md
├── assets/
│   ├── brand/                   # Logo SVG/PNG, syndicate.ico, syndicate.rc
│   └── fonts/                   # Bundled Noto card fonts (OFL)
├── docs/                        # ARCHITECTURE, USER_GUIDE, SETTINGS, screenshots/
├── migrations/                  # 0001_init.sql ... 0010_fetch_languages.sql
└── src/
    ├── main.rs                  # gpui_kit::application() entrypoint
    ├── app.rs                   # SyndicateCore (db, runtime, vault key, scheduler), AppSnapshot, Route
    ├── i18n.rs                  # Languages, scripts, verified Google News editions
    ├── scheduler.rs             # Automation loop: search, live-post sync, drafting, paced publishing
    ├── domain/models.rs         # Niche, CanonicalArticle, NicheDraft, FacebookPage, settings types
    ├── db/mod.rs                # SQLite connection, versioned migrations, settings & CRUD
    ├── crypto/                  # envelope.rs (AES-GCM DEK/KEK), vault.rs (master key)
    ├── ingestion/               # Google News URLs, feed ingestion, fuzzy dedupe, discovery
    ├── fetcher/                 # batchexecute resolver, direct fetch + headless browser fallback
    ├── parser/, extraction/     # RSS/Atom parsing, title cleaning, article extraction
    │                            # (scraper for metadata, dom_smoothie/Readability for the body;
    │                            #  page text beats a JSON-LD teaser; AMP fallback in ingestion)
    ├── ai/                      # pool, runner, drafting (provider chain), language detection
    ├── media/                   # Image inspection
    ├── renderer/                # card.rs (3-grid HTML -> PNG via Edge/Chrome), fonts.rs
    ├── publisher/               # facebook.rs (Graph API), pipeline.rs (publish, previews, live sync)
    └── ui/
        ├── shell.rs             # Sidebar, routing, background tasks
        ├── views.rs             # Overview, Niches & Feeds, Review queue, AI Providers, Facebook
        ├── niches.rs            # Niche editor entity
        ├── brand.rs             # Brand Studio entity
        ├── draft_editor.rs      # Review Gate draft editor entity
        └── settings.rs          # Validated settings panel entity
```

---

## 5. Phased Implementation Roadmap

- **Phase 0 (Scaffold)**: Blueprint, Cargo manifest, SQLite migration, `gpui-kit` multi-view desktop shell, core module contracts.
- **Phase 1 (Persistence & Vault)**: Complete SQLite repository layer, `v1-aes-gcm` vault integration, Niche & Facebook Page CRUD forms.
- **Phase 2 (Ingestion & Extraction)**: Full RSS/Atom + Google News harvest loop, `batchexecute` decoder, Readability body + image extraction, SHA-256 & fuzzy deduplication.
- **Phase 3 (AI Transformation)**: Ollama local provider + Groq/Gemini/CF rotation, structured JSON drafting, hashtag & hook generation.
- **Phase 4 (Visual Branding & Facebook Delivery)**: Headless Edge/Chrome 3-grid PNG rendering, Facebook Graph API photo/gallery/link/text publishing, `/debug_token` health checks, and first-comment attribution.
- **Phase 5 (Automation & Packaging)**: Background `tokio` scheduler, keyboard-driven Review Gate (`A`/`R`/`E`/`P`), release binary builds.

### Status (December 2026)

Phases 0–5 are wired end to end:

- **Ingestion**: Google News search terms + RSS feeds, articles linked to the niche that found them, cross-outlet fuzzy dedupe (`src/ingestion/dedupe.rs`, Echosphere `dedupe.py`).
- **AI drafting** (`src/ai/drafting.rs`): Groq → Gemini → Cloudflare Workers AI first, local Ollama last; Bengali sources go through Echosphere's English bridge (bn → en → bn); keys managed on the AI Providers screen and encrypted with the vault key (`src/crypto/vault.rs`).
- **Publishing** (`src/publisher/pipeline.rs`): approve → 3-grid card via local Edge/Chrome → Page post → sources in first comment → `delivery_logs`; failures retry 3× then land in Failed. New outlets for a live story are added to the post (Echosphere `updator.py`).
- **Automation** (`src/scheduler.rs`): opt-in loop for ingest → live sync → draft, and paced publishing of approved drafts inside a posting window.

- **Languages** (`src/i18n.rs`): niches post in one language and search Google News in one or more; each language maps to verified editions. Cards embed bundled Noto fonts per script (`src/renderer/fonts.rs`).
- **UI**: stateful screens (niche editor, Brand Studio, draft editor, settings) are their own GPUI entities that emit events to the shell, which refreshes its snapshot.

Deliberately not ported from Echosphere: Telegram review bot, entity/history research, competitor tracking, R2/S3 storage and proxy pools, reels/video, AI image generation.
