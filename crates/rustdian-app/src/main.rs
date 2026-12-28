#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas_board;
mod command_modal;
mod file_drag;
mod file_explorer;
mod graph_view;
mod pdf_doc;
mod pdf_view;
mod player;
mod shell;
#[allow(dead_code)]
mod showcase;
mod search_suggest;
mod text_field;
mod theme;
mod tooltip;
mod workspace_state;

use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use rustdian_theme::{RustdianAssets, load_deferred_fonts, load_fonts};

use crate::{shell::AppShell, theme::AppTheme};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(unix)]
    if let Some(code) = shell::control::run_from_arguments(&args) {
        std::process::exit(code);
    }
    let control = args.iter().any(|arg| arg == "--control");
    // Plain blending is what comes closest to the original's text on both themes.
    for (name, value) in [("ZED_FONTS_GAMMA", "1.0"), ("ZED_FONTS_GRAYSCALE_ENHANCED_CONTRAST", "0.0")] {
        if std::env::var_os(name).is_none() {
            // SAFETY: no other thread has started yet.
            unsafe { std::env::set_var(name, value) };
        }
    }
    Application::new()
        .with_assets(RustdianAssets)
        .run(move |cx: &mut App| {
            let loaded_fonts = load_fonts(cx);
            cx.set_global(AppTheme::dark().with_fonts(&loaded_fonts));

            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            // Without a vault to open, the only window is the one to choose it.
            let (width, height) = match rustdian_core::AppConfig::load().valid_last_vault() {
                Some(_) => shell::WINDOW_SIZE,
                None => shell::starter::STARTER_SIZE,
            };
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(TitlebarOptions {
                    title: Some("rustdian".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                app_id: Some("rustdian".into()),
                ..Default::default()
            };

            let main_window = match cx.open_window(options, |window, cx| cx.new(|cx| AppShell::new(window, cx))) {
                #[cfg(unix)]
                Ok(window) if control => {
                    if let Err(error) = shell::control::serve(window, cx) {
                        eprintln!("No se pudo abrir el control externo: {error}");
                    }
                    window
                }
                Ok(window) => window,
                Err(err) => {
                    eprintln!("Error al abrir la ventana principal de rustdian: {err:#}");
                    cx.quit();
                    return;
                }
            };

            cx.activate(true);

            // Load secondary font weights, MathJax faces, and fontconfig mono lookup off the UI thread.
            let text_system = cx.text_system().clone();
            cx.spawn(async move |cx| {
                let mono = cx
                    .background_executor()
                    .spawn(async move { load_deferred_fonts(&text_system) })
                    .await;
                let _ = cx.update(|cx| {
                    if let Some(mono) = mono {
                        let _ = main_window.update(cx, |shell, _, cx| {
                            shell.update_default_monospace_font(mono, cx);
                        });
                    }
                    cx.refresh_windows();
                });
            })
            .detach();
        });
}
