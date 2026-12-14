# Syndicate implementation status

> Historical notes from the early phases. Current status is in [CHANGELOG.md](CHANGELOG.md) and the Status section of [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

This file tracks implementation work against the desktop-first roadmap.

## Changes in this iteration

### Phase 2 — ingestion foundation

- Added `run_ingestion_once` in `src/ingestion/mod.rs` as a platform-independent asynchronous ingestion service. It reads active niches and first-class search terms from SQLite, generates each Google News RSS URL from the niche locale, and also processes configured active RSS/Atom feeds.
- Added feed retrieval with bounded HTTP timeouts, RSS/Atom parsing, Google News redirect resolution, publisher-page fetching with the existing direct-request/local-browser fallback, and native article extraction.
- Normalizes relative feed item links against the feed URL, removes URL fragments, prefers publisher canonical URLs and extracted headlines, and retains feed summaries when full article extraction is unavailable.
- Added SHA-256 URL hashing and duplicate-safe canonical article persistence. The service reports feed checks/errors, items seen, saved articles, duplicate skips, and article fetch failures.
- Added `Database::save_canonical_item` and a regression test proving duplicate URL hashes are ignored.
- Added a non-blocking GPUI **Run Ingestion Now** action. It runs the async service on the app's Tokio runtime without blocking the UI thread and reports feed/item/save/duplicate/failure counts on completion.
- Added a recent-discovered-articles panel backed by `Database::list_canonical_articles`, showing title, publisher, publication date, status, content preview, and canonical URL.
- The UI refreshes its local snapshot after each run so newly saved articles appear immediately. The manual run is connected; automatic background polling and durable ingestion history remain future work.

### Phase 1 — niche search configuration

- Added first-class `niche_search_terms` persistence in migration `0002_niche_search_terms.sql`; each Google News query is independently editable, pausable, and removable rather than being represented as a manually supplied RSS URL.
- Added per-niche `target_country` with an idempotent schema upgrade; search terms inherit the niche language and country when Google News RSS URLs are generated.
- Migrated existing niche `topic_keywords` and legacy niche-scoped Google News source queries into first-class search-term records; removed migrated Google News rows from the generic source table while preserving non-Google RSS/Atom sources.
- Added search-term CRUD and activation operations, and exposed generated Google News URLs in the Niche & Feeds view. The search input can save a term to the first configured niche.
- Expanded the Rust Google News query compiler with Echosphere's OR groups, mandatory `+term`, phrase-aware exclusions, multiple `site:` OR filters, `allintitle:`, `inurl:`, `allinurl:`, and `allintext:` operators.
- Added `src/extraction`, a platform-independent native Rust HTML article extractor using the existing `scraper` dependency.
- Extractor reads canonical URL, OpenGraph/Twitter metadata, JSON-LD NewsArticle/Article fields, author, publication date, lead image, and article body; it resolves relative URLs against the source page URL.
- Added extraction unit tests for metadata, JSON-LD, relative image URLs, paragraph fallback, and empty/unextractable pages.
- Added SQLite `save_niche`, `save_source`, `delete_source`, and `update_draft_content` operations.
- Added database tests for niche persistence and source create/delete behavior.

## Not yet verified

- This environment does not have `rustc` or `cargo`; compilation, formatting, clippy, and Rust test execution could not be run here. The new SQL migration was executed against SQLite separately.
- The extractor is heuristic and needs testing against a representative corpus of real publisher pages before production use.
- This is native Rust extraction, not a binding to Python Trafilatura. It avoids adding a new dependency and avoids a scraper-version conflict. Trafilatura can still be evaluated later if corpus testing shows extraction quality is insufficient.

## Next implementation priorities

1. Run `cargo fmt --check`, `cargo check`, and `cargo test` on the Windows/MSVC development machine.
2. Test live Google News ingestion and extraction against representative publisher pages; improve extraction and retry behavior from observed failures.
3. Add due-time-aware background polling using each stream's configured interval and persisted last-poll outcomes.
4. Complete niche create/edit/delete and search-term edit controls in the GPUI view.
5. Implement provider fallback orchestration and structured output validation.
6. Implement Facebook OAuth callback/deep-link flow and Page discovery; never collect Facebook passwords.
7. Implement publish dispatch with approval checks, encrypted token retrieval, delivery logs, and retry policy.
8. Wire remaining UI controls to repository/service operations.
9. Split desktop-only browser/rendering and process dependencies from the future Android-compatible core.
