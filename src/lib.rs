//! Integrity — 本地文件哈希计算与校验。
//!
//! 本库只包含与平台无关的核心逻辑：流式分块哈希、标准校验清单解析/导出、
//! 数据模型与设置。另含界面共享的文案表与导出/后台任务逻辑（`i18n`、`ops`），
//! 桌面壳为 GPUI（`src/main.rs` + `src/app.rs` + `src/view.rs`）。

pub mod hash;
pub mod i18n;
pub mod manifest;
pub mod model;
pub mod ops;
pub mod util;

pub use hash::{Algo, HashOutcome, MultiHash, Progress};
pub use manifest::{Checks, Entry, ParseResult};
pub use model::{
    FileItem, HistoryDetail, HistoryItem, HistoryKind, Settings, TaskResult, ThemeMode,
    VerifyRow, VerifyStatus,
};
