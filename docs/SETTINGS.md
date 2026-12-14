# Settings Reference

All settings are on **Facebook & Settings**, below Automation. Values are checked before
they are saved, and the scheduler picks up changes within a minute. Each setting is stored
in the `global_settings` table under the key shown.

## Automatic Posting

| Setting | Key | Default | Allowed | What it does |
| --- | --- | --- | --- | --- |
| Posting hours | `scheduler.posting_hours` | `08-23` | `HH-HH`, 0 to 24 | Local hours when approved drafts may be posted automatically. `22-06` runs overnight. |
| Minutes between posts | `scheduler.min_minutes_between_posts` | 30 | 1 to 1440 | Smallest gap between two automatic posts. |
| Posts per day | `scheduler.max_posts_per_day` | 12 | 0 to 100 | Most automatic posts per local day. Publish Now ignores it. |
| Search every (minutes) | `scheduler.poll_interval_minutes` | 30 | 5 to 1440 | How often automation searches for stories. |
| Write drafts automatically | `scheduler.auto_draft` | On | On / Off | After each automatic search, write drafts for new stories. |

Automation itself is switched with **Turn On / Turn Off** (`scheduler.enabled`).

## AI Writing

| Setting | Key | Default | Allowed | What it does |
| --- | --- | --- | --- | --- |
| Drafts per niche per run | `ai.drafts_per_niche_per_run` | 10 | 1 to 50 | Caps AI calls per run, so free quotas last the day. |
| Bengali quality bridge | `ai.bengali_english_bridge` | On | On / Off | For Bengali posts from Bengali sources, translate to English first and then write. Better wording, one extra AI call per draft. |

## Duplicate Stories

| Setting | Key | Default | Allowed | What it does |
| --- | --- | --- | --- | --- |
| Same-story match | `dedupe.fuzzy_threshold` | 0.82 | 0.50 to 0.99 | How alike two headlines must be to count as one story. Higher merges less. |
| Compare with last (hours) | `dedupe.window_hours` | 72 | 1 to 336 | How far back new headlines are compared. |
| Add new outlets to live posts | `facebook.update_live_post_on_duplicate` | On | On / Off | When another outlet covers a story you already posted, add it to that post's sources comment. |

## Advanced

| Setting | Key | Default | Allowed | What it does |
| --- | --- | --- | --- | --- |
| Facebook Graph API version | `facebook.graph_api_version` | `v26.0` | `vNN.N` | Used for new Page connections. Change only when Meta retires the version. |
| Browser for cards | `browser.headless_path` | empty | Existing `.exe` | Leave empty to find Edge or Chrome automatically. |
| Local Ollama URL | `ai.ollama_base_url` | `http://localhost:11434/v1` | `http(s)://` | Only used if you run Ollama yourself. Free cloud services are always tried first. |

## Bengali Font in the App

| Setting | Key | Default | What it does |
| --- | --- | --- | --- |
| Bengali font | `ui.bengali_font` | empty (UN Bangla) | Font for Bengali text on the app's screens. `system:Name` for an installed font, `google:Name` for a downloaded Google Font. Applies as soon as it is picked. |

## Per-niche settings

These are set per niche rather than globally:

- **Niches & Feeds:** country, posting language, search languages, tone, keywords,
  hashtags, source line label, sources in first comment, active.
- **Brand Studio:** post type, card size, brand name, logo, headline size, card font,
  colours. The card font is stored in `niche_branding.font_path` as empty (bundled
  default), `system:Name` or `google:Name`; Google Fonts are saved under
  `<data folder>\fonts\google\`.

## Environment variables

| Variable | What it does |
| --- | --- |
| `SYNDICATE_DATA_DIR` | Use another data folder (demo or test profile). |
| `SYNDICATE_MASTER_KEY` | A secret of your own to use as the vault key instead of `vault.key`. Use the same value every time, or stored keys cannot be read. |
| `SYNDICATE_START_ROUTE` | Screen to open at launch: `overview`, `niches`, `review`, `brand`, `ai`, `facebook`. |
| `RUST_LOG` | Log detail in debug builds, for example `syndicate=debug`. |
