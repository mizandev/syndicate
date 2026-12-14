// Release builds are a GUI app with no console window; debug builds keep the console for logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Syndicate desktop entrypoint powered by GPUI Kit (`gpui-kit = "0.12.0"`).

use gpui_kit::assets::Assets;
use gpui_kit::*;
use tracing_subscriber::EnvFilter;

use syndicate::ui::SyndicateShell;

fn main() {
    // Debug builds pick up development settings and keys from .env.
    syndicate::dev_env::load();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let app = gpui_kit::application().with_assets(Assets);

    app.run(move |cx| {
        gpui_kit::init(cx);

        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1240.), px(820.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some("Syndicate".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::open_window(window_options, cx, |window, cx| {
            cx.new(|cx| SyndicateShell::new(window, cx))
        })
        .expect("failed to open Syndicate desktop window");
    });
}
