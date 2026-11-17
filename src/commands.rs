//! Tauri 命令层：文件选择、计算、校验、导出、历史与设置的 IPC 接口。
//!
//! 界面状态全部在前端；本层只做真实 I/O 与哈希，结果经事件推回。

use integrity::hash::{self, Algo};
use integrity::manifest::{self, Checks, ParseResult};
use integrity::model::{self, alloc_id, FileItem, HistoryItem, Settings, TaskResult, VerifyRow, VerifyStatus};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

/// 任务运行状态：取消信号 + 当前任务代号。以 Arc 管理，可安全移入后台线程。
pub struct JobState {
    pub cancel: AtomicBool,
    pub seq: Mutex<u64>,
}

impl JobState {
    fn begin(&self) {
        self.cancel.store(false, Ordering::SeqCst);
        let mut s = self.seq.lock().unwrap();
        *s += 1;
    }
    fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    fn canceled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

impl Default for JobState {
    fn default() -> Self {
        JobState {
            cancel: AtomicBool::new(false),
            seq: Mutex::new(0),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ManifestInfo {
    pub name: String,
    pub path: String,
    pub lines: usize,
    pub entries: usize,
    pub checks: Checks,
}

#[derive(Clone, Serialize)]
struct CalcProgress {
    read: u64,
    total: u64,
    chunks: usize,
    name: String,
    files_done: usize,
    files_total: usize,
}

#[derive(Clone, Serialize)]
struct VerifyProgress {
    done: usize,
    total: usize,
}

/// `ids` 与 `paths` 按下标对应；缺省或长度不足时回落到新分配的 id。
/// 计算时前端会传回已选文件的 id，保证结果记录与文件列表共用同一标识。
fn file_items(paths: Vec<PathBuf>, ids: &[u64]) -> Vec<FileItem> {
    let mut items = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (i, p) in paths.into_iter().enumerate() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let id = ids.get(i).copied().unwrap_or_else(alloc_id);
        if let Ok(f) = FileItem::from_path(id, p) {
            items.push(f);
        }
    }
    items
}

fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---------- 文件选择 ----------

#[tauri::command]
pub async fn pick_files() -> Result<Vec<FileItem>, String> {
    let paths = rfd::FileDialog::new().set_title("Integrity").pick_files();
    Ok(paths.map(|p| file_items(p, &[])).unwrap_or_default())
}

/// 拖放落下的路径 → FileItem（去重、读元数据）。
#[tauri::command]
pub async fn files_from_paths(paths: Vec<String>) -> Result<Vec<FileItem>, String> {
    Ok(file_items(paths.into_iter().map(PathBuf::from).collect(), &[]))
}

#[tauri::command]
pub async fn pick_manifest() -> Result<Option<ManifestInfo>, String> {
    let path = rfd::FileDialog::new()
        .set_title("Integrity")
        .add_filter("校验清单", &["sha256", "sha1", "sha512", "md5", "sums", "txt"])
        .pick_file();
    match path {
        Some(p) => load_manifest_inner(p).map(Some),
        None => Ok(None),
    }
}

// ---------- 清单载入 ----------

fn load_manifest_inner(path: PathBuf) -> Result<ManifestInfo, String> {
    let bytes = std::fs::read(&path).map_err(err_str)?;
    let parsed: ParseResult = manifest::parse_manifest_bytes(&bytes);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let lines = std::str::from_utf8(&bytes)
        .unwrap_or("")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    Ok(ManifestInfo {
        name,
        path: path.to_string_lossy().into_owned(),
        lines,
        entries: parsed.entries.len(),
        checks: parsed.checks,
    })
}

#[tauri::command]
pub async fn load_manifest(path: String) -> Result<ManifestInfo, String> {
    load_manifest_inner(PathBuf::from(path))
}

// ---------- 计算 ----------

#[tauri::command]
pub async fn start_calc(
    app: AppHandle,
    state: State<'_, Arc<JobState>>,
    paths: Vec<String>,
    ids: Option<Vec<u64>>,
    algos: Vec<Algo>,
    chunk: usize,
) -> Result<(), String> {
    if paths.is_empty() || algos.is_empty() {
        return Ok(());
    }
    state.begin();
    let app = app.clone();
    let state = state.inner().clone();
    let ids = ids.unwrap_or_default();
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let files = file_items(paths, &ids);
        let total_files = files.len();
        let mut tasks: Vec<TaskResult> = Vec::new();

        for (idx, f) in files.iter().enumerate() {
            if state.canceled() {
                break;
            }
            let should_cancel = || state.canceled();
            let app2 = app.clone();
            let on_progress = move |p: hash::Progress| {
                let _ = app2.emit(
                    "calc-progress",
                    CalcProgress {
                        read: p.read,
                        total: p.total,
                        chunks: p.chunks,
                        name: p.name,
                        files_done: idx,
                        files_total: total_files,
                    },
                );
            };
            match hash::hash_file(&f.path, &f.name, &algos, chunk, &on_progress, &should_cancel) {
                Ok(outcome) => {
                    tasks.push(TaskResult::from_outcome(
                        f.clone(),
                        &algos,
                        outcome,
                        if f.size == 0 { Some("空文件".into()) } else { None },
                    ));
                }
                Err(hash::HashError::Canceled) => break,
                Err(e) => {
                    let _ = app.emit("calc-error", e.to_string());
                    return;
                }
            }
        }

        if !tasks.is_empty() {
            let mut hist = model::load_history();
            for t in &tasks {
                hist.insert(0, HistoryItem::from_task(t));
            }
            let _ = model::save_history(&hist);
        }
        let canceled = state.canceled();
        let _ = app.emit(
            "calc-done",
            serde_json::json!({ "canceled": canceled, "tasks": tasks }),
        );
    });
    Ok(())
}

// ---------- 校验 ----------

#[tauri::command]
pub async fn start_verify(
    app: AppHandle,
    state: State<'_, Arc<JobState>>,
    manifest_path: String,
    targets: Vec<String>,
    chunk: usize,
    threads: usize,
) -> Result<(), String> {
    state.begin();
    let app = app.clone();
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = match std::fs::read(&manifest_path) {
            Ok(b) => b,
            Err(e) => {
                let _ = app.emit("verify-done", serde_json::json!({ "error": e.to_string() }));
                return;
            }
        };
        let parsed = manifest::parse_manifest_bytes(&bytes);
        let mname = PathBuf::from(&manifest_path)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| manifest_path.clone());
        let mdir = PathBuf::from(&manifest_path)
            .parent()
            .map(PathBuf::from)
            .unwrap_or_default();
        let target_paths: Vec<PathBuf> = targets.into_iter().map(PathBuf::from).collect();
        let manifest_dir = mdir.clone();
        let should_cancel = || state.canceled();

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads.max(1))
            .build()
            .unwrap_or_else(|_| rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap());

        let total = parsed.entries.len();
        let rows: Vec<VerifyRow> = pool.install(|| {
            use rayon::prelude::*;
            let counter = std::sync::atomic::AtomicUsize::new(0);
            parsed
                .entries
                .par_iter()
                .map(|e| {
                    let done = counter.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = app.emit("verify-progress", VerifyProgress { done, total });
                    if state.canceled() {
                        let mut r = VerifyRow::from_entry(e, &mname);
                        r.status = VerifyStatus::Error;
                        r.reason = Some("已取消".into());
                        return r;
                    }
                    let mut r = VerifyRow::from_entry(e, &mname);
                    if let Some(reason) = &e.reason {
                        r.status = VerifyStatus::Error;
                        r.reason = Some(reason.clone());
                        return r;
                    }
                    // 目标定位：清单同目录相对路径优先，其次与所选目标按名称匹配
                    let resolved = {
                        let direct = manifest_dir.join(&e.name);
                        if direct.is_file() {
                            Some(direct)
                        } else {
                            target_paths.iter().find_map(|t| {
                                let tn = t
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                if tn == e.name || t.to_string_lossy().ends_with(&e.name) {
                                    Some(t.clone())
                                } else {
                                    None
                                }
                            })
                        }
                    };
                    let Some(tp) = resolved else {
                        r.status = VerifyStatus::Error;
                        r.reason = Some("文件缺失".into());
                        return r;
                    };
                    match hash::hash_file(&tp, &e.name, &[e.algo], chunk, &|_| {}, &should_cancel) {
                        Ok(outcome) => {
                            let actual = outcome.hashes.get(&e.algo).cloned();
                            r.actual = actual.clone();
                            r.size = outcome.bytes;
                            r.chunks = outcome.chunks.len();
                            let (status, reason) = model::compare(&e.hash, actual.as_deref(), None);
                            r.status = status;
                            r.reason = reason;
                        }
                        Err(hash::HashError::Canceled) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some("已取消".into());
                        }
                        Err(hash::HashError::Changed(s)) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some(s);
                        }
                        Err(e2) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some(e2.to_string());
                        }
                    }
                    r
                })
                .collect()
        });

        let canceled = state.canceled();
        if !canceled {
            let mut hist = model::load_history();
            for r in &rows {
                hist.insert(0, HistoryItem::from_row(r));
            }
            let _ = model::save_history(&hist);
        }
        let _ = app.emit(
            "verify-done",
            serde_json::json!({ "canceled": canceled, "rows": rows, "checks": parsed.checks }),
        );
    });
    Ok(())
}

/// 手动预期值校验：对每个目标文件计算单一算法，与用户输入值比较。
#[tauri::command]
pub async fn start_verify_value(
    app: AppHandle,
    state: State<'_, Arc<JobState>>,
    expect: String,
    algo: Algo,
    targets: Vec<String>,
    chunk: usize,
    threads: usize,
) -> Result<(), String> {
    let expect = expect.trim().to_ascii_lowercase();
    if expect.is_empty() || !expect.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("摘要格式不符".into());
    }
    if targets.is_empty() {
        return Ok(());
    }
    state.begin();
    let app2 = app.clone();
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = targets.into_iter().map(PathBuf::from).collect();
        let total = paths.len();
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads.max(1))
            .build()
            .unwrap_or_else(|_| rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap());
        let should_cancel = || state.canceled();

        let rows: Vec<VerifyRow> = pool.install(|| {
            use rayon::prelude::*;
            let counter = std::sync::atomic::AtomicUsize::new(0);
            paths
                .par_iter()
                .map(|p| {
                    let done = counter.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = app2.emit("verify-progress", VerifyProgress { done, total });
                    let name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| p.to_string_lossy().into_owned());
                    let mut r = VerifyRow {
                        file: name.clone(),
                        algo,
                        expect: expect.clone(),
                        actual: None,
                        status: VerifyStatus::Error,
                        reason: None,
                        manifest: "manual".into(),
                        size: 0,
                        chunks: 0,
                    };
                    if state.canceled() {
                        r.reason = Some("已取消".into());
                        return r;
                    }
                    match hash::hash_file(p, &name, &[algo], chunk, &|_| {}, &should_cancel) {
                        Ok(outcome) => {
                            let actual = outcome.hashes.get(&algo).cloned();
                            r.actual = actual.clone();
                            r.size = outcome.bytes;
                            r.chunks = outcome.chunks.len();
                            let (status, reason) = model::compare(&expect, actual.as_deref(), None);
                            r.status = status;
                            r.reason = reason;
                        }
                        Err(hash::HashError::Canceled) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some("已取消".into());
                        }
                        Err(hash::HashError::Changed(s)) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some(s);
                        }
                        Err(e) => {
                            r.status = VerifyStatus::Error;
                            r.reason = Some(e.to_string());
                        }
                    }
                    r
                })
                .collect()
        });

        let canceled = state.canceled();
        if !canceled && !rows.is_empty() {
            let mut hist = model::load_history();
            for r in &rows {
                hist.insert(0, HistoryItem::from_row(r));
            }
            let _ = model::save_history(&hist);
        }
        let _ = app2.emit(
            "verify-done",
            serde_json::json!({ "canceled": canceled, "rows": rows }),
        );
    });
    Ok(())
}

#[tauri::command]
pub async fn cancel_job(state: State<'_, Arc<JobState>>) -> Result<(), String> {
    state.stop();
    Ok(())
}

// ---------- 导出 ----------

#[tauri::command]
pub async fn export_manifest(
    algo: Algo,
    pairs: Vec<(String, String)>,
) -> Result<Option<String>, String> {
    let text = manifest::export_manifest(algo, &pairs);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let path = rfd::FileDialog::new()
        .set_title("Integrity")
        .set_file_name(algo.manifest_name())
        .add_filter("校验清单", &["sha256", "sha1", "sha512", "md5"])
        .save_file();
    let Some(path) = path else { return Ok(None) };
    std::fs::write(&path, text).map_err(err_str)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

// ---------- 历史 / 设置 ----------

#[tauri::command]
pub async fn load_history() -> Result<Vec<HistoryItem>, String> {
    Ok(model::load_history())
}

#[tauri::command]
pub async fn delete_history(ids: Vec<u64>) -> Result<Vec<HistoryItem>, String> {
    let mut items = model::load_history();
    items.retain(|h| !ids.contains(&h.id));
    let _ = model::save_history(&items);
    Ok(items)
}

#[tauri::command]
pub async fn clear_history() -> Result<Vec<HistoryItem>, String> {
    let items: Vec<HistoryItem> = Vec::new();
    let _ = model::save_history(&items);
    Ok(items)
}

#[tauri::command]
pub async fn load_settings() -> Result<Settings, String> {
    Ok(Settings::load())
}

#[tauri::command]
pub async fn save_settings(settings: Settings) -> Result<(), String> {
    settings.save().map_err(err_str)
}
