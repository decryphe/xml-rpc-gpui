#![deny(warnings)]

mod app;
mod model;
mod settings;
mod ui;
mod ui_helpers;
mod ui_state;
mod xmlrpc;

use gpui::*;
use gpui_component::{Theme, ThemeRegistry};
use std::path::PathBuf;

fn main() {
    let app = Application::new().with_assets(gpui_component_assets::Assets);

    app.run(move |cx| {
        gpui_component::init(cx);
        init_theme(cx);

        cx.spawn(async move |cx| {
            app::open_main_window(cx);
            Ok::<(), ()>(())
        })
        .detach();
    });
}

fn init_theme(cx: &mut App) {
    let theme_name = SharedString::from("Ayu Light");

    if let Err(err) = ThemeRegistry::watch_dir(PathBuf::from("./src"), cx, move |cx| {
        if let Some(theme) = ThemeRegistry::global(cx).themes().get(&theme_name).cloned() {
            Theme::global_mut(cx).apply_config(&theme);
        }
    }) {
        eprintln!("Failed to watch theme directory: {err}");
    }
}
