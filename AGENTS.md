# AGENTS.md — Syndicate

## Overview
**Syndicate** is a native, zero-cost Rust desktop workstation powered by **GPUI Kit (`gpui-kit = "1.0.0"`)** and **local SQLite (`rusqlite`)** for curating niche interests and publishing them to **Facebook Pages**.

Core design architecture and migration mapping from `echosphere` live in [docs/ARCHITECTURE.md](file:///c:/Users/Hello/projects/syndicate/docs/ARCHITECTURE.md).

## Strict Zero-Cost Mandate
1. **No paid recurring infrastructure**: Never introduce paid databases, paid proxies, paid headless browser SaaS, or mandatory paid LLM APIs.
2. **Local-first storage & rendering**:
   - Store relational data in local SQLite (`migrations/0001_init.sql`).
   - Store fetched images and rendered social cards in local app data (`%LOCALAPPDATA%/syndicate/media`).
   - Upload photos directly to Facebook Graph API as binary multipart payloads (`POST /{page_id}/photos`) rather than requiring cloud storage.
   - Render HTML brand cards and bypass JS-heavy pages using the user's locally installed **Microsoft Edge / Google Chrome** binary in headless mode.
3. **Free-tier & local AI only**:
   - Support local **Ollama** (`http://localhost:11434/v1`) and rotated free-tier keys (**Groq**, **Google Gemini**, **Cloudflare Workers AI**).
4. **Envelope encryption**:
   - API keys (`system_secrets`) and Facebook Page tokens (`facebook_pages.token_envelope`) must use AES-GCM-256 DEK/KEK envelope encryption (`src/crypto/envelope.rs`) and never be stored in plaintext.

## GPUI Kit & Windows Build Rules
- Depend on `gpui-kit = "1.0.0"` directly (`use gpui_kit::*;`, `use gpui_kit::component::*;`). Do not mix separate upstream `gpui` versions.
- Always register `.with_assets(gpui_kit::assets::Assets)` on `gpui_kit::application()` and call `gpui_kit::init(cx)` before opening windows.
- On Windows, build using the **MSVC** Rust toolchain (`x86_64-pc-windows-msvc`) with Visual Studio 2022 C++ Build Tools (MSVC + Windows SDK) and `cmake` on `PATH`.

## Development Setup
- Copy `.env.example` to `.env` for development keys. Only debug builds read it (`src/dev_env.rs`); the keys are copied into the encrypted vault at start-up. Never commit `.env`, `vault.key` or a database.
- The development search term is `SYNDICATE_DEV_SEARCH_TERMS` in `.env` ("Job Syndicate BD"), with `SYNDICATE_DEV_TOPIC_KEYWORDS` and `SYNDICATE_DEV_SEARCH_LANGUAGES`; debug builds apply them to the first niche at start-up. `cargo run --example search_languages` tries translation and search on an in-memory database; `cargo run --example ai_models` lists each key's chat models, best first.
- Set `SYNDICATE_DATA_DIR` to a scratch folder to keep test data out of the real library (`%LOCALAPPDATA%\syndicate\Syndicate\data`). `SYNDICATE_START_ROUTE` opens one screen (overview, niches, review, brand, ai, facebook, settings).
- If the app is running, `cargo build` cannot replace `target\debug\syndicate.exe`; build to another folder with `CARGO_TARGET_DIR` instead of stopping it.
- `cargo run --example article_audit -- --fetch` saves news pages to `tests/fixtures/articles/` (git-ignored: publishers own them) and scores the article reader; keep the average at 98 or more.
- Format with `cargo fmt`; CI (`.github/workflows/ci.yml`) checks formatting, clippy and tests on Windows.
- Do not work around bot checks or CAPTCHAs (e.g. Cloudflare challenges); report the site as unreachable.

## Git
- The user manages Git. Leave finished work as uncommitted changes in the working tree, and say which files changed.
- Do not stage, commit, amend, stash, switch or create branches, merge, rebase, reset, discard changes, tag, push or open pull requests unless the user asks for that step in the current request. One request does not cover later ones.
- Read-only commands (`git status`, `git diff`, `git log`, `git show`, `git blame`) are fine.

## Project Tracking
- `docs/project/BOARD.md` lists all work; `docs/project/PROCESS.md` explains it. Before starting a task, find its row or add one with the next free number, and move it to In progress with today's date.
- When the work is built and tests pass, move the row to Review / test and say what the user should check. Only the user moves rows to Done.
- Add two or three lines to today's `docs/devlog/YYYY-MM-DD.md`: what changed, why, and what went wrong. Add a line under Unreleased in `CHANGELOG.md` if users will notice.
- Record choices that are expensive to reverse in `docs/decisions/`.
- Leave Est and Actual hours to the user; never invent them. Put problems and ideas you notice along the way in the Inbox instead of fixing them unasked.

## Verification Commands
```powershell
cargo fmt --all --check
cargo check
cargo test
cargo clippy --all-targets
cargo run
```
