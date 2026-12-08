# Syndicate implementation status

This file tracks implementation work against the desktop-first roadmap.

## Changes in this iteration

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
2. Complete niche create/edit/delete and search-term edit controls in the GPUI view; search-term add/pause/remove controls and repository operations now exist.
3. Add a canonical-item repository operation with URL hashing and duplicate-safe inserts.
4. Connect feed polling -> parsing -> article fetching -> extraction -> canonical-item persistence.
5. Implement provider fallback orchestration and structured output validation.
6. Implement Facebook OAuth callback/deep-link flow and Page discovery; never collect Facebook passwords.
7. Implement publish dispatch with approval checks, encrypted token retrieval, delivery logs, and retry policy.
8. Wire remaining UI controls to repository/service operations.
9. Split desktop-only browser/rendering and process dependencies from the future Android-compatible core.
