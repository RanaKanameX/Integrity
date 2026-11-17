//! 构建脚本：tauri_build 负责读取 tauri.conf.json、生成上下文，
//! 并在 Windows 目标下把 `icons/icon.ico` 与版本信息（取自 tauri.conf.json）
//! 编入 PE 的 `.rsrc` 资源节（tauri-winres 纯 Rust 实现 .res 写入，无需 rc.exe）。

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        tauri_build::build();
    }
}
