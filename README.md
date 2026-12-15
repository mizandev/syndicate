<p align="center">
  <img src="assets/brand/syndicate-256.png" width="112" alt="Syndicate logo" />
</p>

<h1 align="center">Syndicate</h1>

<p align="center">
  A Windows desktop app that finds news in your niche, writes Facebook posts with free AI,
  designs a branded card for each one, and publishes to your Facebook Pages after you approve.
  <br />
  Everything runs on your PC. There is no monthly bill.
</p>

<p align="center">
  <img src="docs/screenshots/overview.png" width="820" alt="Syndicate Overview screen" />
</p>

---

## What it does

1. **Finds stories.** Each niche has search terms. Syndicate searches Google News for them, in
   one or several languages, plus any RSS feeds you add, and saves the articles locally.
2. **Merges duplicates.** When several outlets report the same story, they are merged into
   one, and every outlet is credited.
3. **Writes drafts.** Free-tier AI (Groq, then Google Gemini, then Cloudflare Workers AI)
   rewrites each story as a Facebook post in the niche's language and tone. A local Ollama
   model is used only as a last resort, if you run one.
4. **Waits for you.** Nothing is posted until you approve it in Post Review, where you can
   edit the headline and caption and preview the card.
5. **Publishes.** Approved drafts go to the niche's Facebook Page as a branded card, the
   source photo, a link preview or plain text, with source links in the first comment.
6. **Keeps posts current.** If another outlet covers a story you already posted, it is added
   to that post's sources.
7. **Runs on a schedule, if you want.** Automation searches, drafts and posts approved drafts
   inside your posting hours, spaced out and capped per day.

## Languages

Syndicate posts and searches in English, Bengali, Hindi, Marathi, Tamil, Arabic, Spanish,
French, Portuguese, German, Italian, Indonesian, Malay, Turkish and Russian. Urdu and Nepali
can be posting languages; Google News has no edition to search them in.

A niche can search in several languages at once and post in one. Cards use fonts bundled with
the app, so headlines render the same on any PC: **UN Bangla** for Bengali (including Bengali
mixed with English) and Noto for Devanagari, Arabic-script, Tamil and Latin. Arabic-script
headlines run right to left. Each niche can switch its card font to one installed on the PC
or to any free Google Font, which the app downloads once. Bengali text inside the app also
uses UN Bangla, changeable in Settings.

<p align="center">
  <img src="docs/screenshots/cards.png" width="520" alt="Cards in Bengali, Hindi, Arabic and Tamil" />
</p>

## Zero cost by design

| Part | How it stays free |
| --- | --- |
| Database | SQLite file on your PC |
| Article fetching | Direct from your PC, with your installed Edge or Chrome as a fallback |
| Card design | Rendered by your installed Edge or Chrome in the background |
| AI writing | Free tiers of Groq, Gemini and Cloudflare Workers AI, rotated across keys |
| Images | Uploaded straight to Facebook from your disk, no cloud storage |
| Secrets | AI keys and Page tokens are encrypted (AES-256-GCM) before they are saved |

## Get started

Read the **[User Guide](docs/USER_GUIDE.md)**. In short:

1. Download or build the app (below).
2. **AI Providers:** add at least one free key.
3. **Niches & Feeds:** set up a niche, its languages and search terms.
4. **Facebook:** connect your Page with a Page access token and pick which niche it posts for.
5. Click **Search Now**, then **Write Drafts**, then review and approve in **Post Review**.

### Download

Get the zip from the [latest release](https://github.com/mizandev/syndicate/releases/latest),
unpack it and run `syndicate.exe`. Windows may say "Windows protected your PC", because the
app isn't signed with a paid certificate: choose **More info > Run anyway** if you trust it.

With Rust and the build tools below installed, `cargo install syndicates` also works. The
package is called `syndicates`; the program it installs is `syndicate`.

### Build from source (Windows)

You need:

- Visual Studio 2022 Build Tools with **Desktop development with C++** (MSVC and Windows SDK)
- CMake on `PATH`
- Rust with the MSVC toolchain

```powershell
winget install Rustlang.Rustup Kitware.CMake Microsoft.VisualStudio.2022.BuildTools
rustup default stable-x86_64-pc-windows-msvc
```

Then, in this folder:

```powershell
cargo run --release
```

The app is then at `target\release\syndicate.exe`. Microsoft Edge (built into Windows) or
Google Chrome must be installed for card rendering.

## About the project

Running a Facebook Page around one subject means checking many news sites, spotting the same
story told five ways, rewriting it, making an image and crediting the sources, every day.
The services that do this usually charge monthly and keep your Page access on their servers.
Syndicate does that work on your own PC with free tools, and leaves the decision to publish
with you.

Four ideas shape it:

- **You approve every post.** Automation finds, drafts and schedules. It never posts
  something you have not approved.
- **Sources get credit.** Posts name the outlets that reported the story, and link to them.
- **Your data is yours.** The library, keys and Page tokens stay on your PC, and keys and
  tokens are encrypted.
- **Language is not an afterthought.** Bengali and other non-Latin scripts are searched,
  written and drawn properly.

Syndicate is version 0.5.0 and in active development. It publishes to Facebook Pages only,
and is built and tested on Windows. It is not affiliated with Meta or Google.

Please check each draft against its source before approving it: AI can get facts wrong. You
are responsible for what your Page publishes, including the rights to photos you reuse.

## Author

Syndicate is designed and maintained by **Mizan@mizandev**. It grew out of Echosphere, an
earlier web-based version of the same idea.

## Documentation

The guides are also a website: **[mizandev.github.io/syndicate](https://mizandev.github.io/syndicate/)**.

- [User Guide](docs/USER_GUIDE.md): first run, free keys, Facebook tokens, daily use, troubleshooting
- [Settings Reference](docs/SETTINGS.md): every setting and what it changes
- [Search tips](docs/SEARCH_TIPS.md), [questions and answers](docs/FAQ.md) and [use cases](docs/USE_CASES.md)
- [How people use it](docs/COMMUNITY.md), and how to share your own story
- [Architecture](docs/ARCHITECTURE.md): how the code is organised
- [Changelog](CHANGELOG.md)
- [Roadmap](docs/project/ROADMAP.md) and [board](docs/project/BOARD.md): what is planned and in progress
- [Decisions](docs/decisions/README.md): why it is built this way
- [AGENTS.md](AGENTS.md): rules for contributors and coding agents

## Development

```powershell
cargo check
cargo test
cargo clippy --all-targets
```

Two environment variables help when developing:

- `SYNDICATE_DATA_DIR` runs the app against another data folder, such as a demo profile.
- `SYNDICATE_START_ROUTE` opens a screen at launch: `overview`, `niches`, `review`, `brand`,
  `ai` or `facebook`.

Built with [GPUI Kit](https://gpui-kit.com/) (`gpui-kit = "1.0.0"`).

## License

Copyright (C) 2026 Mizan@mizandev.

Syndicate is free software under the [GNU General Public License v3.0](LICENSE)
(`GPL-3.0-only`). Bundled fonts keep their own licence, the SIL Open Font License 1.1:
UN Bangla (UNDP Bangladesh) and Noto (Google). See `assets/fonts/`.
