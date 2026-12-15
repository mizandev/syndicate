# Board

Every piece of work has one row here, and moves down the page from Inbox to Done. How it
works is in [PROCESS.md](PROCESS.md); the bigger picture is in [ROADMAP.md](ROADMAP.md).

- **Type:** Feature, Bug, Idea, Chore, Docs. **Size:** S (under 2 hours), M (about a day),
  L (several days; split it before starting).
- **Est / Actual** are hours of your time. **Started / Finished** are dates.
- Next free number: **SYN-028**

## Current sprint

Goal: _not set yet. Pick one sentence and up to five rows from Ready._

Dates: _start_ to _end_

## In progress

| ID | Type | Task | Size | Est | Started |
| --- | --- | --- | --- | --- | --- |

## Review / test

Built, waiting for a check on the real app or account.

| ID | Type | Task | What to check | Est | Started |
| --- | --- | --- | --- | --- | --- |
| SYN-001 | Bug | Articles of a niche don't show up in the library | Search Now on the real library, then the niche's button | | 2026-12-15 |
| SYN-002 | Chore | Crate upgrades, including GPUI Kit 1.0 | Saved AI keys and Page tokens still work; write a draft | | 2026-12-15 |
| SYN-006 | Chore | Move the history to SHA-256 and push it to [GitHub](https://github.com/mizandev/syndicate) | Pushed, CI passed. Delete `syndicate-git-sha1-backup` when satisfied | | 2026-12-15 |
| SYN-007 | Feature | Draft a GitHub release when a version is tagged | Actions > Release > Run workflow, then run the exe from the zip | | 2026-12-15 |
| SYN-023 | Chore | Dependabot, security policy and [GitHub settings](GITHUB_SETUP.md) | Work through the settings page; a Dependabot pull request appears | | 2026-12-15 |
| SYN-012 | Feature | Publish `syndicates` on crates.io from a GitHub release | The [first-time steps](GITHUB_SETUP.md#cratesio), then the crate page shows the version | | 2026-12-15 |
| SYN-009 | Docs | Documentation site with FAQ, use cases and user stories | Set [Pages](GITHUB_SETUP.md#repository) to GitHub Actions, push `main`, open the site | | 2026-12-15 |
| SYN-022 | Chore | WakaTime for Claude Code | A new Claude Code session shows up on the WakaTime dashboard | | 2026-12-15 |
| SYN-003 | Feature | Log files, Open Logs Folder, Report a Problem | Buttons at the bottom of Settings | | 2026-12-15 |

## Ready

Clear enough to start, most important first.

| ID | Type | Task | Done when | Size | Est |
| --- | --- | --- | --- | --- | --- |
| SYN-004 | Bug | Fix the Google News search builder | The problems you see are listed here, and each has a test | M | |
| SYN-005 | Chore | Publish one post to a real Facebook Page | Card, caption and first comment appear as previewed | S | |

## Backlog

Wanted, not yet clear or not yet due.

| ID | Type | Task | Size |
| --- | --- | --- | --- |
| SYN-008 | Docs | Retake the screenshots: they show old menu names | S |
| SYN-010 | Feature | User Guide inside the app, from the same Markdown file | M |
| SYN-011 | Feature | Choose the Bengali font for reading text in the app (UN Bangla reads small) | S |
| SYN-013 | Chore | Clear the remaining clippy suggestions, then make warnings fail CI | S |
| SYN-014 | Docs | Retire `PHASE_STATUS.md`: this board and the changelog replace it | S |
| SYN-015 | Feature | Warn when a new version is available on GitHub | M |

## Inbox

New ideas, requests and feedback, unsorted. Empty this once a week.

| ID | Type | Idea | From | Added |
| --- | --- | --- | --- | --- |
| SYN-016 | Idea | App screens in Bengali and other languages | Project notes | 2026-12-14 |
| SYN-017 | Idea | AI-made images when a story has no usable photo (free tier only) | Echosphere | 2026-12-14 |
| SYN-018 | Idea | Publish to other social platforms | `Cargo.toml` description | 2026-12-15 |
| SYN-024 | Idea | Offer Syndicate through `winget install` | Release planning | 2026-12-15 |
| SYN-025 | Idea | Free code signing for open source, to avoid the Windows warning | Release planning | 2026-12-15 |
| SYN-026 | Chore | List the licences of all crates used in the download | Release planning | 2026-12-15 |
| SYN-027 | Docs | Serve the documentation site from a subdomain of Mizan's own domain (set `site-url` to `/` in `site/book.toml`) | Mizan | 2026-12-15 |

## Done

Newest first. Hours were not tracked before the board existed, so they are left out rather
than guessed.

| ID | Type | Task | Version | Est | Actual | Finished |
| --- | --- | --- | --- | --- | --- | --- |
| SYN-019 | Chore | Board, roadmap, devlog, decision records and GitHub issue forms | next | | | 2026-12-15 |
| SYN-020 | Feature | About panel, author and version details | 0.5.0 | | | 2026-12-15 |
| SYN-021 | Feature | Article tools, blocked sites, AI model choice | 0.5.0 | | | 2026-12-15 |

Earlier work is in the [changelog](../../CHANGELOG.md).

## Dropped

| ID | Task | Why |
| --- | --- | --- |
