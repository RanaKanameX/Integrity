//! Integrity — 本地文件哈希计算与校验工具（GPUI 桌面应用）。
//!
//! 界面全部为 Rust 原生 GPUI 元素（`view.rs`），应用状态与后台任务位于
//! `app.rs`，核心逻辑位于 `integrity` 库中，可跨平台单测。

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod icons;
mod input;
mod theme;
mod view;

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, Application, Bounds, KeyBinding, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};

fn main() {
    env_logger::init();

    #[cfg(target_os = "linux")]
    let platform: Rc<dyn gpui::Platform> = gpui_platform_linux::current_platform(false);
    #[cfg(target_os = "windows")]
    let platform: Rc<dyn gpui::Platform> = Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false)
            .expect("failed to initialize Windows platform"),
    );
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("Integrity 目前仅支持 Linux 与 Windows 目标");

    Application::with_platform(platform).run(|cx: &mut App| {
        cx.set_app_identity("app.integrity.local", "Integrity");
        cx.bind_keys([
            KeyBinding::new("escape", view::Dismiss, None),
            KeyBinding::new("backspace", input::Backspace, Some("HexInput")),
            KeyBinding::new("delete", input::Delete, Some("HexInput")),
            KeyBinding::new("left", input::Left, Some("HexInput")),
            KeyBinding::new("right", input::Right, Some("HexInput")),
            KeyBinding::new("shift-left", input::SelectLeft, Some("HexInput")),
            KeyBinding::new("shift-right", input::SelectRight, Some("HexInput")),
            KeyBinding::new("ctrl-a", input::SelectAll, Some("HexInput")),
            KeyBinding::new("home", input::Home, Some("HexInput")),
            KeyBinding::new("end", input::End, Some("HexInput")),
            KeyBinding::new("ctrl-v", input::Paste, Some("HexInput")),
            KeyBinding::new("ctrl-c", input::Copy, Some("HexInput")),
            KeyBinding::new("ctrl-x", input::Cut, Some("HexInput")),
        ]);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let icon = image::load_from_memory_with_format(
            include_bytes!("../assets/icon64.png"),
            image::ImageFormat::Png,
        )
        .ok()
        .map(|img| Arc::new(img.to_rgba8()));

        let bounds = Bounds::centered(None, size(px(1024.), px(680.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Integrity".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            focus: true,
            show: true,
            is_movable: true,
            is_resizable: true,
            is_minimizable: true,
            window_min_size: Some(size(px(860.), px(580.))),
            app_id: Some("app.integrity.local".into()),
            icon,
            window_background: WindowBackgroundAppearance::Opaque,
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            let app = cx.new(|cx| app::IntegrityApp::new(window, cx));
            let focus = app.read(cx).root_focus.clone();
            window.focus(&focus, cx);
            app
        })
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
