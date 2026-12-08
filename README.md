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
