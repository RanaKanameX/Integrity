//! 数据模型：一次操作 = 一个文件 + 该次所选算法集合。
//!
//! 计算、校验、历史共用这一模型；计算模块与校验模块各自持有文件选择，互不共享。

use crate::hash::{Algo, ChunkInfo, HashOutcome};
use crate::manifest::Entry;
use crate::util::now_stamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileItem {
    /// 稳定标识，与结果记录共享：点击上方已选文件即可定位到对应结果。
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: String,
}

impl FileItem {
    pub fn from_path(id: u64, path: PathBuf) -> io::Result<Self> {
        let m = fs::metadata(&path)?;
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let modified = m
            .modified()
            .ok()
            .map(|t| {
                let d: chrono::DateTime<chrono::Local> = t.into();
                d.format("%Y-%m-%d %H:%M").to_string()
            })
            .unwrap_or_else(|| "—".into());
        Ok(FileItem {
            id,
            path,
            name,
            size: m.len(),
            modified,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskResult {
    pub id: u64,
    pub file: FileItem,
    pub algos: Vec<Algo>,
    pub hashes: BTreeMap<Algo, String>,
    pub times_ms: BTreeMap<Algo, f64>,
    pub chunks: Vec<ChunkInfo>,
    pub bytes: u64,
    pub elapsed_ms: f64,
    pub stamp: String,
    pub tag: Option<String>,
}

impl TaskResult {
    pub fn from_outcome(
        file: FileItem,
        algos: &[Algo],
        outcome: HashOutcome,
        tag: Option<String>,
    ) -> Self {
        TaskResult {
            id: file.id,
            file,
            algos: algos.to_vec(),
            hashes: outcome.hashes,
            times_ms: outcome.times_ms,
            chunks: outcome.chunks,
            bytes: outcome.bytes,
            elapsed_ms: outcome.elapsed_ms,
            stamp: now_stamp(),
            tag,
        }
    }

    pub fn hash(&self, a: Algo) -> Option<&str> {
        self.hashes.get(&a).map(String::as_str)
    }

    pub fn preferred(&self, want: Algo) -> Algo {
        if self.algos.contains(&want) {
            want
        } else {
            self.algos.first().copied().unwrap_or(Algo::Sha256)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerifyStatus {
    Match,
    Mismatch,
    Error,
}

impl VerifyStatus {
    pub fn label(self) -> &'static str {
        match self {
            VerifyStatus::Match => "匹配",
            VerifyStatus::Mismatch => "失败",
            VerifyStatus::Error => "错误",
        }
    }
    /// 稳定的状态代码，供前端按语言翻译展示。
    pub fn code(self) -> &'static str {
        match self {
            VerifyStatus::Match => "match",
            VerifyStatus::Mismatch => "mismatch",
            VerifyStatus::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifyRow {
    pub file: String,
    pub algo: Algo,
    pub expect: String,
    pub actual: Option<String>,
    pub status: VerifyStatus,
    pub reason: Option<String>,
    pub manifest: String,
    pub size: u64,
    pub chunks: usize,
}

impl VerifyRow {
    pub fn from_entry(e: &Entry, manifest: &str) -> Self {
        let status = if e.reason.is_some() {
            VerifyStatus::Error
        } else {
            VerifyStatus::Match
        };
        VerifyRow {
            file: e.name.clone(),
            algo: e.algo,
            expect: e.hash.clone(),
            actual: None,
            status,
            reason: e.reason.clone(),
            manifest: manifest.to_string(),
            size: 0,
            chunks: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "跟随系统",
            ThemeMode::Light => "浅色",
            ThemeMode::Dark => "深色",
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|x| *x == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

pub const CHUNK_OPTIONS: [(usize, &str); 4] = [
    (256 * 1024, "256 KiB"),
    (512 * 1024, "512 KiB"),
    (1024 * 1024, "1 MiB"),
    (4 * 1024 * 1024, "4 MiB"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Zh,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Zh, Lang::En];
    pub fn label(self) -> &'static str {
        match self {
            Lang::Zh => "中文",
            Lang::En => "English",
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub theme: ThemeMode,
    #[serde(default)]
    pub lang: Lang,
    pub default_algo: Algo,
    pub chunk: usize,
    pub threads: usize,
    /// 是否记忆计算页上次选择的算法组合（「关于」页可开关）。
    #[serde(default = "default_true")]
    pub remember_calc_algos: bool,
    /// 上次在计算页选择的算法（按选择顺序，启用记忆时在启动时恢复）。
    #[serde(default)]
    pub last_calc_algos: Vec<Algo>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeMode::System,
            lang: Lang::Zh,
            default_algo: Algo::Sha256,
            chunk: 512 * 1024,
            threads: 4,
            remember_calc_algos: true,
            last_calc_algos: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryKind {
    Calc,
    Verify,
}

impl HistoryKind {
    pub fn label(self) -> &'static str {
        match self {
            HistoryKind::Calc => "计算",
            HistoryKind::Verify => "校验",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum HistoryDetail {
    Calc(TaskResult),
    Verify(VerifyRow),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: u64,
    pub kind: HistoryKind,
    pub name: String,
    pub algos: Vec<Algo>,
    pub status: String,
    pub stamp: String,
    pub detail: HistoryDetail,
}

impl HistoryItem {
    pub fn from_task(t: &TaskResult) -> Self {
        HistoryItem {
            id: next_id(),
            kind: HistoryKind::Calc,
            name: t.file.name.clone(),
            algos: t.algos.clone(),
            status: "done".into(),
            stamp: t.stamp.clone(),
            detail: HistoryDetail::Calc(t.clone()),
        }
    }
    pub fn from_row(r: &VerifyRow) -> Self {
        HistoryItem {
            id: next_id(),
            kind: HistoryKind::Verify,
            name: r.file.clone(),
            algos: vec![r.algo],
            status: r.status.code().into(),
            stamp: now_stamp(),
            detail: HistoryDetail::Verify(r.clone()),
        }
    }
}

/// 分配一个全局唯一 id（文件、任务、历史共用计数器）。
pub fn alloc_id() -> u64 {
    next_id()
}

fn next_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(1);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    N.fetch_add(1, Ordering::Relaxed) ^ t
}

/// 用户数据目录：软件所在目录下的 `data` 子目录（便携，首次写入时自动创建）。
pub fn config_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir)
        .join("data")
}

fn read_json<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let p = config_dir().join(name);
    let bytes = fs::read(p).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_json<T: Serialize>(name: &str, value: &T) -> io::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    fs::write(dir.join(name), bytes)
}

impl Settings {
    pub fn load() -> Self {
        read_json("settings.json").unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        write_json("settings.json", self)
    }

    /// 启动时计算页应恢复的算法组合：未启用记忆或未保存过时使用默认全选。
    pub fn restored_calc_algos(&self) -> Vec<Algo> {
        if !self.remember_calc_algos {
            return Algo::ALL.to_vec();
        }
        let mut out = Vec::new();
        for &a in &self.last_calc_algos {
            if !out.contains(&a) {
                out.push(a);
            }
        }
        if out.is_empty() {
            Algo::ALL.to_vec()
        } else {
            out
        }
    }
}

pub fn load_history() -> Vec<HistoryItem> {
    read_json("history.json").unwrap_or_default()
}

pub fn save_history(items: &[HistoryItem]) -> io::Result<()> {
    write_json("history.json", &items.to_vec())
}

/// 由清单条目与实际目标文件比对，得出三态之一。
pub fn compare(
    expect: &str,
    actual: Option<&str>,
    reason: Option<&str>,
) -> (VerifyStatus, Option<String>) {
    if let Some(r) = reason {
        return (VerifyStatus::Error, Some(r.to_string()));
    }
    match actual {
        None => (VerifyStatus::Error, Some("文件缺失".into())),
        Some(a) if a.eq_ignore_ascii_case(expect) => (VerifyStatus::Match, None),
        Some(_) => (VerifyStatus::Mismatch, None),
    }
}

/// 从清单条目解析出的文件名定位待校验文件：只允许清单同目录下的相对路径。
pub fn resolve_target(base: &Path, name: &str) -> Option<PathBuf> {
    if validate_relative(name).is_err() {
        return None;
    }
    let p = base.join(name);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn validate_relative(name: &str) -> Result<(), &'static str> {
    crate::manifest::validate_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::now_full;

    #[test]
    fn theme_order_and_cycle() {
        assert_eq!(ThemeMode::ALL[0], ThemeMode::System);
        assert_eq!(ThemeMode::System.next(), ThemeMode::Light);
        assert_eq!(ThemeMode::Dark.next(), ThemeMode::System);
        assert_eq!(ThemeMode::ALL[0].label(), "跟随系统");
    }

    #[test]
    fn three_states() {
        assert_eq!(compare("abc", Some("abc"), None).0, VerifyStatus::Match);
        assert_eq!(compare("abc", Some("abd"), None).0, VerifyStatus::Mismatch);
        assert_eq!(compare("abc", None, None).0, VerifyStatus::Error);
        assert_eq!(compare("abc", Some("abc"), Some("路径越界")).0, VerifyStatus::Error);
    }

    #[test]
    fn settings_and_history_roundtrip_json() {
        let s = Settings::default();
        let txt = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&txt).unwrap();
        assert_eq!(back.theme, ThemeMode::System);
        assert_eq!(back.default_algo, Algo::Sha256);
        assert!(back.remember_calc_algos);
        assert_eq!(back.restored_calc_algos(), Algo::ALL.to_vec());

        // 旧版 settings.json 无新字段时仍可载入，记忆默认开启。
        let legacy = r#"{"theme":"System","default_algo":"SHA-256","chunk":524288,"threads":4}"#;
        let old: Settings = serde_json::from_str(legacy).unwrap();
        assert!(old.remember_calc_algos);
        assert_eq!(old.restored_calc_algos(), Algo::ALL.to_vec());

        // 记忆关闭时忽略保存的组合；启用时按原顺序恢复并去重。
        let mut s2 = Settings::default();
        s2.remember_calc_algos = true;
        s2.last_calc_algos = vec![Algo::Sha512, Algo::Md5, Algo::Sha512];
        assert_eq!(s2.restored_calc_algos(), vec![Algo::Sha512, Algo::Md5]);
        s2.remember_calc_algos = false;
        assert_eq!(s2.restored_calc_algos(), Algo::ALL.to_vec());
        let txt = serde_json::to_string(&s2).unwrap();
        let back2: Settings = serde_json::from_str(&txt).unwrap();
        assert!(!back2.remember_calc_algos);
        assert_eq!(back2.last_calc_algos, vec![Algo::Sha512, Algo::Md5, Algo::Sha512]);

        let h = vec![HistoryItem {
            id: 1,
            kind: HistoryKind::Calc,
            name: "a.bin".into(),
            algos: vec![Algo::Sha256, Algo::Sha1],
            status: "完成".into(),
            stamp: now_full(),
            detail: HistoryDetail::Verify(VerifyRow {
                file: "a.bin".into(),
                algo: Algo::Sha256,
                expect: "a".repeat(64),
                actual: Some("a".repeat(64)),
                status: VerifyStatus::Match,
                reason: None,
                manifest: "SHA256SUMS.sha256".into(),
                size: 1,
                chunks: 1,
            }),
        }];
        let txt = serde_json::to_string(&h).unwrap();
        let back: Vec<HistoryItem> = serde_json::from_str(&txt).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].algos.len(), 2);
    }

    #[test]
    fn task_result_shares_file_id() {
        let p = std::env::temp_dir().join("integrity-model-test.bin");
        fs::write(&p, b"abc").unwrap();
        let f = FileItem::from_path(42, p.clone()).unwrap();
        let outcome = HashOutcome {
            hashes: crate::hash::hash_bytes(b"abc", &Algo::ALL),
            times_ms: BTreeMap::new(),
            chunks: vec![],
            bytes: 3,
            elapsed_ms: 1.0,
        };
        let t = TaskResult::from_outcome(f, &Algo::ALL, outcome, None);
        let _ = fs::remove_file(&p);
        assert_eq!(t.id, 42);
        assert_eq!(t.hashes.get(&Algo::Sha256).unwrap().len(), 64);
        assert_eq!(t.preferred(Algo::Md5), Algo::Md5);
    }
}
