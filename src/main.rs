//! Integrity — Windows 本地文件哈希计算与校验工具（Tauri 壳）。
//!
//! 界面为内嵌 Web 前端（ui/），核心逻辑位于 `integrity` 库中，可跨平台单测。

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod commands;

use tauri::{DragDropEvent, Emitter, WindowEvent};

fn main() {
    use std::sync::Arc;
    tauri::Builder::default()
        .manage(Arc::new(commands::JobState::default()))
        .setup(|app| {
            // 窗口图标：与标题栏品牌图标同源（无系统装饰时任务栏/Alt-Tab 使用）
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let rgba = include_bytes!("../assets/icon64.rgba");
                let _ = w.set_icon(tauri::image::Image::new_owned(rgba.to_vec(), 64, 64));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::pick_files,
            commands::files_from_paths,
            commands::pick_manifest,
            commands::load_manifest,
            commands::start_calc,
            commands::start_verify,
            commands::start_verify_value,
            commands::cancel_job,
            commands::export_manifest,
            commands::load_history,
            commands::delete_history,
            commands::clear_history,
            commands::load_settings,
            commands::save_settings,
        ])
        .on_window_event(|window, event| {
            // 拖放：把落点（物理像素）与路径一起交给前端做区域判定
            if let WindowEvent::DragDrop(drag) = event {
                match drag {
                    // 进入/离开窗口时通知前端高亮可放置区域（按当前页决定高亮范围）
                    DragDropEvent::Enter { .. } => {
                        let _ = window.emit("drag-state", serde_json::json!({ "over": true }));
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit("drag-state", serde_json::json!({ "over": false }));
                    }
                    DragDropEvent::Drop { paths, position } => {
                        let _ = window.emit(
                            "drop-files",
                            serde_json::json!({
                                "paths": paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                                "x": position.x,
                                "y": position.y,
                            }),
                        );
                    }
                    _ => {}
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Integrity 启动失败");
}
