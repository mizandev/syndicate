# Syndicate implementation status

This file tracks implementation work against the desktop-first roadmap.

## Changes in this iteration

- Added `src/extraction`, a platform-independent native Rust HTML article extractor using the existing `scraper` dependency.
- Extractor reads canonical URL, OpenGraph/Twitter metadata, JSON-LD NewsArticle/Article fields, author, publication date, lead image, and article body; it resolves relative URLs against the source page URL.
- Added extraction unit tests for metadata, JSON-LD, relative image URLs, paragraph fallback, and empty/unextractable pages.
- Added SQLite `save_niche`, `save_source`, `delete_source`, and `update_draft_content` operations.
- Added database tests for niche persistence and source create/delete behavior.

## Not yet verified

- This environment does not have `rustc` or `cargo`; compilation, formatting, clippy, and test execution could not be run here.
- The extractor is heuristic and needs testing against a representative corpus of real publisher pages before production use.
- This is native Rust extraction, not a binding to Python Trafilatura. It avoids adding a new dependency and avoids a scraper-version conflict. Trafilatura can still be evaluated later if corpus testing shows extraction quality is insufficient.

## Next implementation priorities

1. Run `cargo fmt --check`, `cargo check`, and `cargo test` on the Windows/MSVC development machine.
2. Add a canonical-item repository operation with URL hashing and duplicate-safe inserts.
3. Connect feed polling -> parsing -> article fetching -> extraction -> canonical-item persistence.
4. Implement provider fallback orchestration and structured output validation.
5. Implement Facebook OAuth callback/deep-link flow and Page discovery; never collect Facebook passwords.
6. Implement publish dispatch with approval checks, encrypted token retrieval, delivery logs, and retry policy.
7. Wire UI controls to repository/service operations.
8. Split desktop-only browser/rendering and process dependencies from the future Android-compatible core.
