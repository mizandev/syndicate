# Bundled fonts

All fonts here are compiled into Syndicate, so the app and its cards look the same on
every PC whatever Windows has installed. Every one is licensed under the SIL Open Font
License 1.1 (the `OFL-*.txt` files), which allows bundling with GPL software.

## App UI

| File | Used for |
| --- | --- |
| Anton-Regular.ttf | Page titles, section titles and big numbers (poster style) |
| Archivo-Regular/Medium/SemiBold/Bold.ttf | All other UI text |
| UNBangla-Regular/Bold.ttf | Bengali text in the app (can be changed in Settings) |

Anton and Archivo come from Google Fonts (static TTF instances), downloaded 2026-12-14.

## Social cards (`src/renderer/fonts.rs`)

A card embeds only the scripts its text uses. Text with any Bengali uses UN Bangla
for every character, Latin included, so mixed Bengali and English stays in one
typeface. A niche can override this in Brand Studio with an installed font or a
Google Font.

| File | Covers |
| --- | --- |
| UNBangla-Regular/Bold.ttf | Bengali (and Latin inside Bengali text) |
| NotoSans-Regular/Bold.ttf | Latin, Greek, Cyrillic (English, Spanish, Russian, ...) |
| NotoSansDevanagari-Regular/Bold.ttf | Hindi, Marathi, Nepali |
| NotoSansArabic-Regular/Bold.ttf | Arabic, Urdu |
| NotoSansTamil-Regular/Bold.ttf | Tamil |

UN Bangla is by UNDP Bangladesh (copied from the Echosphere project; its font files
declare OFL 1.1). Noto is from https://github.com/notofonts (unhinted TTF builds).

CJK (Chinese, Japanese, Korean) is not bundled: those fonts are 10+ MB each. Users can
pick a Google Font such as Noto Sans JP per niche instead.

## Fonts the user downloads

Google Fonts picked in Brand Studio or Settings are saved to
`%LOCALAPPDATA%\syndicate\fonts\google\` and registered with the app on start.
