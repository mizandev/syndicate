# Syndicate brand assets

| File | Use |
| --- | --- |
| syndicate-logo.svg | Master logo (edit this one) |
| syndicate-512.png, syndicate-256.png | README, docs, store listings |
| syndicate-64.png | Sidebar logo, compiled into the app |
| syndicate.ico | Windows exe and window icon (16 to 256 px), embedded by `build.rs` |
| syndicate.rc | Resource script: icon resource 1, which GPUI loads for its windows |

The PNGs and ICO were rendered from the SVG with headless Edge and Pillow. If you change
the SVG, regenerate them so the sizes stay in sync.
