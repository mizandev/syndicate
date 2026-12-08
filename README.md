# Syndicate

**Syndicate** is a zero-cost, native desktop workstation built with **Rust** and **[GPUI Kit](https://gpui-kit.com/)** (`gpui-kit = "0.12.0"`) for discovering, transforming, visually branding, and publishing **niche interests to Facebook Pages**.

Derived and generalized from [Echosphere](file:///c:/Users/Hello/projects/echosphere), Syndicate moves the entire content pipeline onto your desktop so your ongoing operating cost stays **\$0/month**.

---

## Zero-Cost Stack (\$0/Month)

| Layer | Technology | Why It Costs \$0 |
| :--- | :--- | :--- |
| **Desktop UI** | `gpui-kit = "0.12.0"` (`gpui` + `gpui-component`) | Native 120 FPS GPU window; no Electron/WebView runtime |
| **Database** | Local SQLite (`rusqlite` bundled, WAL mode) | Unlimited local storage & queries; zero D1/cloud quotas |
| **Ingestion** | Native `reqwest` + Google News builder + `batchexecute` resolver | Runs from your machine; no cloud scraping workers |
| **WAF / Card Renderer** | Local headless Edge / Chrome (`msedge.exe` / `chrome.exe`) | Uses browser already installed on OS instead of Browserless/Render |
| **AI Pipeline** | Local **Ollama** + rotated free-tier **Groq / Gemini / CF** keys | Free-tier quotas + offline local inference |
| **Media & Delivery** | Local disk cache + Facebook Graph API binary multipart upload | Photos upload straight to `/{page_id}/photos` with zero CDN/R2 bill |
| **Vault Security** | AES-GCM-256 (`v1-aes-gcm`) DEK/KEK envelope encryption | Native Rust `aes-gcm` + `sha2` |

---

## Prerequisites (Windows)

Per [GPUI Kit's Installation Guide](https://gpui-kit.com/docs/installation/):
1. **Visual Studio 2022 Build Tools** (or Community) with the **Desktop development with C++** workload (MSVC + Windows SDK).
2. **CMake** installed and available on `PATH` (`cmake --version`).
3. **Rust 1.92+** using the **MSVC** toolchain (`x86_64-pc-windows-msvc`):
   ```powershell
   winget install Rustlang.Rustup Kitware.CMake Microsoft.VisualStudio.2022.BuildTools
   rustup default stable-x86_64-pc-windows-msvc
   ```

---

## Quick Start

```powershell
# Verify compilation & run unit tests
cargo check
cargo test

# Launch the Syndicate desktop app
cargo run
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full architecture overview and Echosphere-to-Syndicate migration map.

## Article Extraction

Syndicate includes a platform-independent native Rust HTML extraction module at
`src/extraction`. It extracts canonical URLs, title, author, publication date,
OpenGraph metadata, JSON-LD article bodies, and paragraph-based article text
from HTML already fetched by the fetcher layer. It uses the existing `scraper`
dependency and does not require Python, Node.js, or a browser. A browser remains
an optional fetch fallback for JavaScript-rendered or WAF-protected pages.

Run extraction unit tests with `cargo test extraction::`.


## Niche search configuration

Google News RSS is the default discovery provider for every niche. Search terms are stored as independent records in `niche_search_terms` and inherit the niche's target language and country. Syndicate generates the Google News RSS URL automatically; users do not need to paste a feed URL. Direct RSS/Atom URLs remain optional additional sources.

The `0002_niche_search_terms.sql` migration converts existing niche keywords and niche-scoped legacy Google News sources into search-term records. The desktop Niche & Feeds view previews generated URLs and currently supports adding terms to the first configured niche. Full niche selection and edit/pause/delete controls remain on the implementation roadmap.
