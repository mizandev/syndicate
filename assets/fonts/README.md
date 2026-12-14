# Bundled card fonts

These Noto fonts are compiled into Syndicate (`src/renderer/fonts.rs`) so branded
cards look the same on every PC, whatever fonts Windows has installed. A card embeds
only the scripts its text uses.

| File | Covers |
| --- | --- |
| NotoSans-Regular/Bold.ttf | Latin, Greek, Cyrillic (English, Spanish, Russian, ...) |
| NotoSansBengali-Regular/Bold.ttf | Bengali |
| NotoSansDevanagari-Regular/Bold.ttf | Hindi, Marathi, Nepali |
| NotoSansArabic-Regular/Bold.ttf | Arabic, Urdu |
| NotoSansTamil-Regular/Bold.ttf | Tamil |

Source: the official Noto project, https://github.com/notofonts (unhinted TTF builds),
downloaded 2026-12-14. Licence: SIL Open Font License 1.1, see `OFL.txt`.

CJK (Chinese, Japanese, Korean) is not bundled: those fonts are 10+ MB each.
