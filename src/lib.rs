//! Integrity — 本地文件哈希计算与校验。
//!
//! 本库只包含与平台无关的核心逻辑：流式分块哈希、标准校验清单解析/导出、
//! 数据模型与设置。桌面壳为 Tauri（`src/main.rs` + `ui/` 前端）。

pub mod hash;
pub mod manifest;
pub mod model;
pub mod util;

pub use hash::{Algo, HashOutcome, MultiHash, Progress};
pub use manifest::{Checks, Entry, ParseResult};
pub use model::{
    FileItem, HistoryDetail, HistoryItem, HistoryKind, Settings, TaskResult, ThemeMode,
    VerifyRow, VerifyStatus,
};
