#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod platform;
mod ui;

use gpui::{
    App, Application, Bounds, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
    prelude::*, px, size,
};

use crate::core::data::{EmojiCatalog, resolve_data_dir};
use crate::core::recents::{RecentsService, resolve_recents_path};
use crate::platform::PlatformCommand;
use crate::ui::app::{EmojiApp, register_app_keybindings};
use crate::ui::fonts::EmojiFontSupport;
use crate::ui::icons::EmbeddedAssets;
use crate::ui::text_input::register_text_input_keybindings;
use crate::ui::theme::{WINDOW_HEIGHT, WINDOW_WIDTH};

fn main() {
    let show_on_start = std::env::args().any(|a| a == "--show");

    #[cfg(target_os = "windows")]
    let _single_instance = match platform::win32::acquire_single_instance() {
        Some(guard) => guard,
        None => {
            // Another instance is already running and has been signaled to open.
            return;
        }
    };

    let data_dir = resolve_data_dir();
    let recents_path = resolve_recents_path();
    let catalog = EmojiCatalog::load(data_dir.clone());
    let recents = RecentsService::load(recents_path);

    let (cmd_tx, cmd_rx) = flume::unbounded::<PlatformCommand>();

    #[cfg(target_os = "windows")]
    platform::win32::spawn_hotkey_listener(cmd_tx);

    Application::new()
        .with_assets(EmbeddedAssets)
        .run(move |cx: &mut App| {
        register_text_input_keybindings(cx);
        register_app_keybindings(cx);

        let emoji_fonts = EmojiFontSupport::init(&data_dir, cx);

        let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        };

        let window_handle = cx
            .open_window(options, move |window, cx| {
                cx.new(|cx| EmojiApp::new(catalog, recents, emoji_fonts, window, cx))
            })
            .expect("Failed to open GPUI overlay window");

        if show_on_start {
            #[cfg(target_os = "windows")]
            let (prev, anchor) = {
                let fg = platform::win32::get_foreground_hwnd();
                (fg, platform::win32::query_caret_anchor(fg))
            };
            #[cfg(not(target_os = "windows"))]
            let (prev, anchor) = (0, None);

            let _ = window_handle.update(cx, |app, window, cx| {
                app.handle_platform_command(
                    PlatformCommand::ShowNormal {
                        prev_hwnd: prev,
                        anchor,
                    },
                    window,
                    cx,
                );
            });
        }

        // Zero-polling async bridge: wakes immediately when Ctrl+Alt+X / Ctrl+Alt+Z
        // or a second-instance wake signal arrives from the Win32 listener thread.
        cx.spawn(async move |cx| {
            while let Ok(cmd) = cmd_rx.recv_async().await {
                let _ = window_handle.update(cx, |app, window, cx| {
                    app.handle_platform_command(cmd, window, cx);
                });
            }
        })
        .detach();
    });
}
