//! 后台任务与导出逻辑（与界面无关，可单测）。
//!
//! 由旧版 Tauri 命令层移植：
//! - 计算任务：逐文件流式哈希、进度回调、取消、空文件标记、错误即停；
//! - 校验任务：清单模式（并行 + 目标定位 + 路径安全检查）与手动预期值模式；
//! - 导出：单文件默认命名规则、按文件单独导出（重名自动编号）、整批完整导出。

use crate::hash::{self, Algo, HashError};
use crate::manifest::{self, Checks, ParseResult};
use crate::model::{
    self, alloc_id, compare, FileItem, HistoryItem, TaskResult, VerifyRow, VerifyStatus,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub struct CalcProgress {
    pub read: u64,
    pub total: u64,
    pub chunks: usize,
    pub name: String,
    pub files_done: usize,
    pub files_total: usize,
}

#[derive(Clone, Debug)]
pub struct VerifyProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug)]
pub struct CalcOutcome {
    pub canceled: bool,
    pub tasks: Vec<TaskResult>,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct VerifyOutcome {
    pub canceled: bool,
    pub rows: Vec<VerifyRow>,
    pub checks: Option<Checks>,
    pub error: Option<String>,
}

/// 清单载入信息（旧版 `ManifestInfo`）。
#[derive(Clone, Debug)]
pub struct ManifestInfo {
    pub name: String,
    pub path: String,
    pub lines: usize,
    pub entries: usize,
    pub checks: Checks,
}

// ---------- 文件选择 ----------

/// `ids` 与 `paths` 按下标对应；缺省或长度不足时回落到新分配的 id。
/// 同一批内按路径去重，读取元数据失败的路径忽略（旧版 `file_items`）。
pub fn file_items(paths: Vec<PathBuf>, ids: &[u64]) -> Vec<FileItem> {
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

/// 读取并解析清单文件（旧版 `load_manifest_inner`）。
/// 先校验扩展名，避免误选大文件时整体读入造成界面卡顿。
pub fn load_manifest_inner(path: &Path) -> Result<ManifestInfo, String> {
    if !manifest::has_manifest_extension(path) {
        return Err("清单文件扩展名不支持".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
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

// ---------- 计算任务 ----------

pub fn run_calc_job(
    paths: &[PathBuf],
    ids: &[u64],
    algos: &[Algo],
    chunk: usize,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(CalcProgress) + Sync),
) -> CalcOutcome {
    let files = file_items(paths.to_vec(), ids);
    let total_files = files.len();
    let mut tasks: Vec<TaskResult> = Vec::new();

    for (idx, f) in files.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let should_cancel = || cancel.load(Ordering::SeqCst);
        let on_p = |p: hash::Progress| {
            on_progress(CalcProgress {
                read: p.read,
                total: p.total,
                chunks: p.chunks,
                name: p.name,
                files_done: idx,
                files_total: total_files,
            });
        };
        match hash::hash_file(&f.path, &f.name, algos, chunk, &on_p, &should_cancel) {
            Ok(outcome) => {
                tasks.push(TaskResult::from_outcome(
                    f.clone(),
                    algos,
                    outcome,
                    if f.size == 0 { Some("空文件".into()) } else { None },
                ));
            }
            Err(HashError::Canceled) => break,
            Err(e) => {
                return CalcOutcome {
                    canceled: cancel.load(Ordering::SeqCst),
                    tasks: Vec::new(),
                    error: Some(e.to_string()),
                };
            }
        }
    }

    CalcOutcome {
        canceled: cancel.load(Ordering::SeqCst),
        tasks,
        error: None,
    }
}

/// 计算完成的历史记录写入（只在非空时写）。
pub fn record_tasks_history(tasks: &[TaskResult]) {
    if tasks.is_empty() {
        return;
    }
    let mut hist = model::load_history();
    for t in tasks {
        hist.insert(0, HistoryItem::from_task(t));
    }
    let _ = model::save_history(&hist);
}

/// 校验完成的历史记录写入（旧版按行插入）。
pub fn record_rows_history(rows: &[VerifyRow]) {
    if rows.is_empty() {
        return;
    }
    let mut hist = model::load_history();
    for r in rows {
        hist.insert(0, HistoryItem::from_row(r));
    }
    let _ = model::save_history(&hist);
}

// ---------- 校验任务 ----------

pub fn run_verify_manifest_job(
    manifest_path: &Path,
    targets: &[PathBuf],
    chunk: usize,
    threads: usize,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(VerifyProgress) + Sync),
) -> VerifyOutcome {
    let paths = [manifest_path.to_path_buf()];
    run_verify_manifests_job(&paths, targets, chunk, threads, cancel, on_progress)
}

/// 当前所选目标文件是否对应清单条目名：条目可以带相对子目录，
/// 逐级匹配路径后缀，并兼容 `/` 与 `\` 两种分隔符。
fn target_matches_entry(target: &Path, entry_name: &str) -> bool {
    let entry_parts: Vec<&str> = entry_name
        .split(|c| c == '/' || c == '\\')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if entry_parts.is_empty() {
        return false;
    }
    let t = target.to_string_lossy();
    let target_parts: Vec<&str> = t
        .split(|c| c == '/' || c == '\\')
        .filter(|p| !p.is_empty())
        .collect();
    target_parts.len() >= entry_parts.len()
        && target_parts[target_parts.len() - entry_parts.len()..] == entry_parts[..]
}

/// 批量清单校验：一次载入多份清单（如同时拖入 001.sha256 与 002.sha256）。
/// 未选择目标文件时，各清单条目分别在所在目录解析同名文件；选择了目标文件时，
/// 条目只与所选目标匹配，且每个所选目标都必须被清单条目覆盖，
/// 未对应上的目标记为错误，避免清单与文件不完全对应却显示全部通过。
/// 行按清单顺序汇总，`manifest` 字段记录来源清单名，输入检查计数合并累计。
pub fn run_verify_manifests_job(
    manifest_paths: &[PathBuf],
    targets: &[PathBuf],
    chunk: usize,
    threads: usize,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(VerifyProgress) + Sync),
) -> VerifyOutcome {
    struct ManifestJob {
        name: String,
        dir: PathBuf,
        entries: Vec<manifest::Entry>,
    }

    let single = manifest_paths.len() == 1;
    let mut jobs: Vec<ManifestJob> = Vec::with_capacity(manifest_paths.len());
    let mut checks = Checks::default();
    for manifest_path in manifest_paths {
        let mname = manifest_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| manifest_path.to_string_lossy().into_owned());
        let loaded = if manifest::has_manifest_extension(manifest_path) {
            std::fs::read(manifest_path).map_err(|e| e.to_string())
        } else {
            Err("清单文件扩展名不支持".into())
        };
        let bytes = match loaded {
            Ok(b) => b,
            Err(e) => {
                return VerifyOutcome {
                    canceled: false,
                    rows: Vec::new(),
                    checks: None,
                    error: Some(if single {
                        e
                    } else {
                        format!("{}: {}", mname, e)
                    }),
                };
            }
        };
        let parsed = manifest::parse_manifest_bytes(&bytes);
        checks.merge(&parsed.checks);
        let manifest_dir = manifest_path.parent().map(PathBuf::from).unwrap_or_default();
        jobs.push(ManifestJob {
            name: mname,
            dir: manifest_dir,
            entries: parsed.entries,
        });
    }

    let target_paths: Vec<PathBuf> = targets.to_vec();
    let has_targets = !target_paths.is_empty();
    let used_targets: Vec<AtomicBool> = target_paths
        .iter()
        .map(|_| AtomicBool::new(false))
        .collect();
    let should_cancel = || cancel.load(Ordering::SeqCst);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .unwrap_or_else(|_| rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap());

    let flat: Vec<(&ManifestJob, &manifest::Entry)> = jobs
        .iter()
        .flat_map(|job| job.entries.iter().map(move |e| (job, e)))
        .collect();
    let total = flat.len();
    let mut rows: Vec<VerifyRow> = pool.install(|| {
        use rayon::prelude::*;
        let counter = std::sync::atomic::AtomicUsize::new(0);
        flat.par_iter()
            .map(|(job, e)| {
                let done = counter.fetch_add(1, Ordering::SeqCst) + 1;
                on_progress(VerifyProgress { done, total });
                if cancel.load(Ordering::SeqCst) {
                    let mut r = VerifyRow::from_entry(e, &job.name);
                    r.status = VerifyStatus::Error;
                    r.reason = Some("已取消".into());
                    return r;
                }
                let mut r = VerifyRow::from_entry(e, &job.name);
                if let Some(reason) = &e.reason {
                    r.status = VerifyStatus::Error;
                    r.reason = Some(reason.clone());
                    return r;
                }
                // 目标定位：选择了目标文件时只匹配所选目标（不再扫描清单同目录），
                // 未选择目标时在清单同目录解析相对路径。
                let resolved = if has_targets {
                    target_paths.iter().enumerate().find_map(|(i, t)| {
                        if target_matches_entry(t, &e.name) {
                            used_targets[i].store(true, Ordering::SeqCst);
                            Some(t.clone())
                        } else {
                            None
                        }
                    })
                } else {
                    let direct = job.dir.join(&e.name);
                    if direct.is_file() {
                        Some(direct)
                    } else {
                        None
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
                        let (status, reason) = compare(&e.hash, actual.as_deref(), None);
                        r.status = status;
                        r.reason = reason;
                    }
                    Err(HashError::Canceled) => {
                        r.status = VerifyStatus::Error;
                        r.reason = Some("已取消".into());
                    }
                    Err(HashError::Changed(s)) => {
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

    let canceled = cancel.load(Ordering::SeqCst);
    if has_targets && !canceled {
        let fallback_algo = jobs
            .first()
            .and_then(|j| j.entries.first().map(|e| e.algo))
            .or_else(|| jobs.first().and_then(|j| manifest::detect_algo(&j.name, None)))
            .unwrap_or(Algo::Sha256);
        for (i, t) in target_paths.iter().enumerate() {
            if used_targets[i].load(Ordering::SeqCst) {
                continue;
            }
            let name = t
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| t.to_string_lossy().into_owned());
            rows.push(VerifyRow {
                file: name,
                algo: fallback_algo,
                expect: String::new(),
                actual: None,
                status: VerifyStatus::Error,
                reason: Some("清单未包含".into()),
                manifest: String::new(),
                size: std::fs::metadata(t).map(|m| m.len()).unwrap_or(0),
                chunks: 0,
            });
        }
    }

    VerifyOutcome {
        canceled,
        rows,
        checks: Some(checks),
        error: None,
    }
}

/// 手动预期值校验的摘要格式校验（旧版 `start_verify_value` 的开头）。
pub fn validate_expect(expect: &str) -> Result<String, String> {
    let expect = expect.trim().to_ascii_lowercase();
    if expect.is_empty() || !expect.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("摘要格式不符".into());
    }
    Ok(expect)
}

pub fn run_verify_value_job(
    expect: &str,
    algo: Algo,
    targets: &[PathBuf],
    chunk: usize,
    threads: usize,
    cancel: &AtomicBool,
    on_progress: &(dyn Fn(VerifyProgress) + Sync),
) -> VerifyOutcome {
    let expect = match validate_expect(expect) {
        Ok(e) => e,
        Err(e) => {
            return VerifyOutcome {
                canceled: false,
                rows: Vec::new(),
                checks: None,
                error: Some(e),
            };
        }
    };
    let paths: Vec<PathBuf> = targets.to_vec();
    let total = paths.len();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .unwrap_or_else(|_| rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap());
    let should_cancel = || cancel.load(Ordering::SeqCst);

    let rows: Vec<VerifyRow> = pool.install(|| {
        use rayon::prelude::*;
        let counter = std::sync::atomic::AtomicUsize::new(0);
        paths
            .par_iter()
            .map(|p| {
                let done = counter.fetch_add(1, Ordering::SeqCst) + 1;
                on_progress(VerifyProgress { done, total });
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
                if cancel.load(Ordering::SeqCst) {
                    r.reason = Some("已取消".into());
                    return r;
                }
                match hash::hash_file(p, &name, &[algo], chunk, &|_| {}, &should_cancel) {
                    Ok(outcome) => {
                        let actual = outcome.hashes.get(&algo).cloned();
                        r.actual = actual.clone();
                        r.size = outcome.bytes;
                        r.chunks = outcome.chunks.len();
                        let (status, reason) = compare(&expect, actual.as_deref(), None);
                        r.status = status;
                        r.reason = reason;
                    }
                    Err(HashError::Canceled) => {
                        r.status = VerifyStatus::Error;
                        r.reason = Some("已取消".into());
                    }
                    Err(HashError::Changed(s)) => {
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

    VerifyOutcome {
        canceled: cancel.load(Ordering::SeqCst),
        rows,
        checks: None,
        error: None,
    }
}

// ---------- 导出 ----------

/// 算法对应的清单扩展名（不含点）。
pub fn manifest_ext(algo: Algo) -> &'static str {
    crate::i18n::algo_ext(algo)
}

/// 单文件导出的默认清单文件名：去掉原文件名扩展名后追加算法扩展名，
/// 如 `001.jpg` → `001.sha256`；若原文件名已以对应扩展名结尾则保持原名
/// （避免 `001.sha256.sha256`）。
pub fn manifest_file_name_for(file_name: &str, algo: Algo) -> String {
    let ext = manifest_ext(algo);
    let low = file_name.to_ascii_lowercase();
    if low.ends_with(&format!(".{}", ext)) {
        return file_name.to_string();
    }
    let (stem, _) = split_ext(file_name);
    let stem = if stem.is_empty() { file_name } else { stem };
    format!("{}.{}", stem, ext)
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

/// 批量按文件导出时的重名处理：`stem.ext` → `stem (2).ext`、`stem (3).ext`…
/// 大小写不敏感判重；带 ` (n)` 后缀的名字从同一基名继续递增编号，
/// 保证最终结果整体不重名。
pub fn unique_manifest_names(names: &[String]) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let mut cand = name.clone();
        if used.contains(&cand.to_ascii_lowercase()) {
            let (stem, ext) = split_ext(name);
            let base = match stem.rfind(" (") {
                Some(i)
                    if i > 0
                        && stem.ends_with(')')
                        && stem[i + 2..stem.len() - 1]
                            .chars()
                            .all(|c| c.is_ascii_digit()) =>
                {
                    &stem[..i]
                }
                _ => stem,
            };
            let mut n = 2usize;
            loop {
                cand = if ext.is_empty() {
                    format!("{} ({})", base, n)
                } else {
                    format!("{} ({}).{}", base, n, ext)
                };
                if !used.contains(&cand.to_ascii_lowercase()) {
                    break;
                }
                n += 1;
            }
        }
        used.insert(cand.to_ascii_lowercase());
        out.push(cand);
    }
    out
}

/// 取任务中具有指定算法摘要的（摘要, 文件名）对（旧版 `export_pairs`）。
pub fn export_pairs(tasks: &[TaskResult], algo: Algo) -> Vec<(String, String)> {
    tasks
        .iter()
        .filter_map(|t| {
            t.hashes
                .get(&algo)
                .map(|h| (h.clone(), t.file.name.clone()))
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct PerFileExport {
    /// 对应的源文件名（用于测试与提示）。
    pub task_name: String,
    /// 生成的清单文件名（同目录内唯一）。
    pub file_name: String,
    /// 清单内容。
    pub text: String,
}

/// 按文件单独导出：每个文件生成一份只含自身校验值的清单。
pub fn per_file_exports(tasks: &[TaskResult], algo: Algo) -> Vec<PerFileExport> {
    let pairs = export_pairs(tasks, algo);
    let base_names: Vec<String> = pairs
        .iter()
        .map(|(_, name)| manifest_file_name_for(name, algo))
        .collect();
    let names = unique_manifest_names(&base_names);
    pairs
        .into_iter()
        .zip(names)
        .map(|((hash, task_name), file_name)| {
            let text = manifest::export_manifest(algo, &[(hash, task_name.clone())]);
            PerFileExport {
                task_name,
                file_name,
                text,
            }
        })
        .collect()
}

/// 整批完整导出：全部校验值写入同一个清单文件。
pub fn batch_export_text(tasks: &[TaskResult], algo: Algo) -> String {
    manifest::export_manifest(algo, &export_pairs(tasks, algo))
}

/// 把按文件单独导出的清单写入目录（自动创建目录）。
/// 失败时错误信息包含出问题的文件名。
pub fn write_export_dir(dir: &Path, exports: &[PerFileExport]) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let mut n = 0;
    for e in exports {
        let p = dir.join(&e.file_name);
        std::fs::write(&p, &e.text).map_err(|err| format!("{}: {}", e.file_name, err))?;
        n += 1;
    }
    Ok(n)
}

/// 保存单个文件时的默认目录：源文件所在目录（存在时），否则当前工作目录。
pub fn default_save_dir(file: &Path) -> PathBuf {
    file.parent()
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .unwrap_or_else(current_save_dir)
}

/// 批量保存时的默认目录：当前工作目录。
pub fn current_save_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::hash_bytes;
    use std::collections::BTreeMap;
    use std::fs;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "integrity-ops-{}-{}-{}",
            tag,
            std::process::id(),
            crate::util::now_full().replace([':', ' ', '-'], "")
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_task(id: u64, name: &str, algos: &[Algo], tag: Option<&str>) -> TaskResult {
        let data = name.as_bytes();
        let hashes = hash_bytes(data, algos);
        TaskResult {
            id,
            file: FileItem {
                id,
                path: PathBuf::from("/tmp").join(name),
                name: name.to_string(),
                size: data.len() as u64,
                modified: "2026-01-01 00:00".into(),
            },
            algos: algos.to_vec(),
            hashes,
            times_ms: BTreeMap::new(),
            chunks: vec![],
            bytes: data.len() as u64,
            elapsed_ms: 0.5,
            stamp: "01-01 00:00".into(),
            tag: tag.map(String::from),
        }
    }

    #[test]
    fn manifest_file_names_follow_algo_extension() {
        assert_eq!(manifest_ext(Algo::Md5), "md5");
        assert_eq!(manifest_ext(Algo::Sha1), "sha1");
        assert_eq!(manifest_ext(Algo::Sha256), "sha256");
        assert_eq!(manifest_ext(Algo::Sha512), "sha512");
        assert_eq!(manifest_file_name_for("report.bin", Algo::Sha256), "report.sha256");
        assert_eq!(manifest_file_name_for("001.jpg", Algo::Sha256), "001.sha256");
        assert_eq!(manifest_file_name_for("001.JPG", Algo::Sha256), "001.sha256");
        assert_eq!(manifest_file_name_for("report.bin", Algo::Md5), "report.md5");
        assert_eq!(manifest_file_name_for("report.sha256", Algo::Sha256), "report.sha256");
        assert_eq!(manifest_file_name_for("REPORT.SHA256", Algo::Sha256), "REPORT.SHA256");
        assert_eq!(manifest_file_name_for("report.sha256", Algo::Sha1), "report.sha1");
        assert_eq!(manifest_file_name_for("a.b.c", Algo::Sha512), "a.b.sha512");
        assert_eq!(manifest_file_name_for("noext", Algo::Sha256), "noext.sha256");
        assert_eq!(manifest_file_name_for(".env", Algo::Sha256), ".env.sha256");
    }

    #[test]
    fn unique_names_avoid_collisions() {
        let names: Vec<String> = ["a.bin.sha256", "A.BIN.SHA256", "a.bin (2).sha256", "x", "X"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let out = unique_manifest_names(&names);
        assert_eq!(out[0], "a.bin.sha256");
        assert_eq!(out[1], "A.BIN (2).SHA256");
        assert_eq!(out[2], "a.bin (3).sha256");
        assert_eq!(out[3], "x");
        assert_eq!(out[4], "X (2)");
        // 大小写不敏感判重
        let low: HashSet<String> = out.iter().map(|s| s.to_ascii_lowercase()).collect();
        assert_eq!(low.len(), out.len());
    }

    #[test]
    fn per_file_exports_and_batch_text() {
        let tasks = vec![
            make_task(1, "a.bin", &Algo::ALL, None),
            make_task(2, "b.txt", &Algo::ALL, None),
            make_task(3, "a.bin", &Algo::ALL, None),
            make_task(5, "001.jpg", &Algo::ALL, None),
        ];
        let exports = per_file_exports(&tasks, Algo::Sha256);
        assert_eq!(exports.len(), 4);
        assert_eq!(exports[0].file_name, "a.sha256");
        assert_eq!(exports[1].file_name, "b.sha256");
        assert_eq!(exports[2].file_name, "a (2).sha256");
        assert_eq!(exports[3].file_name, "001.sha256");
        assert_eq!(exports[0].task_name, "a.bin");
        assert_eq!(exports[2].task_name, "a.bin");
        assert_eq!(exports[3].task_name, "001.jpg");

        // 每份清单只包含对应文件的校验值，且可被解析回同一文件名
        let parsed = manifest::parse_manifest(&exports[1].text);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].name, "b.txt");
        assert_eq!(parsed.entries[0].algo, Algo::Sha256);
        assert_eq!(
            parsed.entries[0].hash,
            tasks[1].hashes.get(&Algo::Sha256).unwrap().clone()
        );

        // 整批导出包含全部校验值
        let batch = batch_export_text(&tasks, Algo::Sha256);
        let parsed = manifest::parse_manifest(&batch);
        assert_eq!(parsed.entries.len(), 4);
        assert_eq!(parsed.entries[0].name, "a.bin");
        assert_eq!(parsed.entries[1].name, "b.txt");
        assert_eq!(parsed.entries[2].name, "a.bin");
        assert_eq!(parsed.entries[3].name, "001.jpg");
        assert!(batch.lines().count() == 4);

        // 未计算该算法的任务不参与导出
        let tasks_md5_only = vec![make_task(4, "only-md5.bin", &[Algo::Md5], None)];
        assert!(per_file_exports(&tasks_md5_only, Algo::Sha256).is_empty());
        assert!(batch_export_text(&tasks_md5_only, Algo::Sha256).trim().is_empty());
        assert_eq!(per_file_exports(&tasks_md5_only, Algo::Md5).len(), 1);
    }

    #[test]
    fn write_export_dir_creates_folder_and_files() {
        let dir = tmp_dir("export");
        let out_dir = dir.join("nested").join("out");
        let tasks = vec![
            make_task(1, "a.bin", &Algo::ALL, None),
            make_task(2, "001.jpg", &Algo::ALL, None),
        ];
        let exports = per_file_exports(&tasks, Algo::Sha256);
        assert_eq!(
            exports.iter().map(|e| e.file_name.as_str()).collect::<Vec<_>>(),
            vec!["a.sha256", "001.sha256"]
        );
        let n = write_export_dir(&out_dir, &exports).unwrap();
        assert_eq!(n, 2);
        assert!(out_dir.join("001.sha256").is_file());
        assert!(!out_dir.join("001.jpg.sha256").exists());
        for e in &exports {
            let on_disk = fs::read_to_string(out_dir.join(&e.file_name)).unwrap();
            assert_eq!(on_disk, e.text);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn calc_job_hashes_all_and_marks_empty_file() {
        let dir = tmp_dir("calc");
        let a = dir.join("a.bin");
        let b = dir.join("empty.bin");
        fs::write(&a, b"hello world").unwrap();
        fs::write(&b, b"").unwrap();
        let cancel = AtomicBool::new(false);
        let outcome = run_calc_job(
            &[a.clone(), b.clone()],
            &[101, 102],
            &Algo::ALL,
            4,
            &cancel,
            &|_| {},
        );
        assert!(outcome.error.is_none());
        assert!(!outcome.canceled);
        assert_eq!(outcome.tasks.len(), 2);
        assert_eq!(outcome.tasks[0].id, 101);
        assert_eq!(outcome.tasks[0].file.name, "a.bin");
        assert_eq!(outcome.tasks[0].hashes.get(&Algo::Sha256).unwrap(), &hash_bytes(b"hello world", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone());
        assert_eq!(outcome.tasks[0].tag, None);
        assert_eq!(outcome.tasks[0].chunks.len(), 3);
        assert_eq!(outcome.tasks[1].tag.as_deref(), Some("空文件"));
        assert_eq!(outcome.tasks[1].chunks.len(), 0);
        assert_eq!(outcome.tasks[1].bytes, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn calc_job_cancel_and_error() {
        let dir = tmp_dir("calc2");
        let a = dir.join("a.bin");
        fs::write(&a, [7u8; 4096]).unwrap();

        // 已取消：直接结束，无任务
        let cancel = AtomicBool::new(true);
        let outcome = run_calc_job(&[a.clone()], &[], &[Algo::Sha256], 64, &cancel, &|_| {});
        assert!(outcome.canceled);
        assert!(outcome.tasks.is_empty());
        assert!(outcome.error.is_none());

        // 缺失文件：与旧版一致，静默忽略，其余文件正常计算
        let cancel = AtomicBool::new(false);
        let missing = dir.join("missing.bin");
        let outcome = run_calc_job(&[a.clone(), missing], &[], &[Algo::Sha256], 64, &cancel, &|_| {});
        assert!(outcome.error.is_none());
        assert_eq!(outcome.tasks.len(), 1);

        // 目标不是普通文件（目录）：读取失败 → 返回错误
        let sub = dir.join("sub");
        fs::create_dir(&sub).unwrap();
        let outcome = run_calc_job(&[sub], &[], &[Algo::Sha256], 64, &cancel, &|_| {});
        assert!(outcome.error.is_some());
        assert!(outcome.tasks.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_manifest_job_three_states_and_checks() {
        let dir = tmp_dir("verify");
        let target = dir.join("good.bin");
        fs::write(&target, b"payload").unwrap();
        let good = hash_bytes(b"payload", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let other = "a".repeat(64);
        let manifest_text = format!(
            "{good}  good.bin\n{other}  missing.bin\n{other}  ../evil.bin\n",
        );
        let mpath = dir.join("SHA256SUMS.sha256");
        fs::write(&mpath, &manifest_text).unwrap();

        let cancel = AtomicBool::new(false);
        let progress_count = std::sync::atomic::AtomicUsize::new(0);
        let outcome = run_verify_manifest_job(
            &mpath,
            &[],
            4096,
            2,
            &cancel,
            &|_p| {
                progress_count.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert!(outcome.error.is_none());
        assert!(!outcome.canceled);
        let checks = outcome.checks.as_ref().unwrap();
        assert_eq!(checks.traversal, 1);
        assert_eq!(checks.passed, 2);
        assert_eq!(progress_count.load(Ordering::SeqCst), 3);

        assert_eq!(outcome.rows.len(), 3);
        assert_eq!(outcome.rows[0].file, "good.bin");
        assert_eq!(outcome.rows[0].status, VerifyStatus::Match);
        assert_eq!(outcome.rows[0].actual.as_deref(), Some(good.as_str()));
        assert_eq!(outcome.rows[0].size, 7);
        assert_eq!(outcome.rows[0].manifest, "SHA256SUMS.sha256");

        assert_eq!(outcome.rows[1].file, "missing.bin");
        assert_eq!(outcome.rows[1].status, VerifyStatus::Error);
        assert_eq!(outcome.rows[1].reason.as_deref(), Some("文件缺失"));

        assert_eq!(outcome.rows[2].status, VerifyStatus::Error);
        assert_eq!(outcome.rows[2].reason.as_deref(), Some("路径越界"));

        // 通过 targets 参数按文件名匹配到别处文件 → 匹配
        let moved = dir.join("other-location");
        fs::create_dir_all(&moved).unwrap();
        let moved_file = moved.join("missing.bin");
        fs::write(&moved_file, b"payload").unwrap();
        let mtext2 = format!("{good}  missing.bin\n");
        let mpath2 = dir.join("SECOND.sha256");
        fs::write(&mpath2, &mtext2).unwrap();
        let outcome = run_verify_manifest_job(&mpath2, &[moved_file], 4096, 1, &cancel, &|_| {});
        assert_eq!(outcome.rows[0].status, VerifyStatus::Match);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_multi_manifest_job_matches_corresponding_files() {
        let dir = tmp_dir("verifymulti");
        let f1 = dir.join("001");
        let f2 = dir.join("002");
        fs::write(&f1, b"one").unwrap();
        fs::write(&f2, b"two").unwrap();
        let h1 = hash_bytes(b"one", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let h2 = hash_bytes(b"two", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let m1 = dir.join("001.sha256");
        let m2 = dir.join("002.sha256");
        fs::write(&m1, format!("{}  001\n", h1)).unwrap();
        fs::write(&m2, format!("{}  002\n", h2)).unwrap();

        let cancel = AtomicBool::new(false);
        let progress_count = std::sync::atomic::AtomicUsize::new(0);
        let out = run_verify_manifests_job(
            &[m1.clone(), m2.clone()],
            &[],
            4096,
            2,
            &cancel,
            &|_p| {
                progress_count.fetch_add(1, Ordering::SeqCst);
            },
        );
        assert!(out.error.is_none());
        assert!(!out.canceled);
        assert_eq!(progress_count.load(Ordering::SeqCst), 2);
        assert_eq!(out.rows.len(), 2);
        assert_eq!(out.rows[0].file, "001");
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[0].manifest, "001.sha256");
        assert_eq!(out.rows[1].file, "002");
        assert_eq!(out.rows[1].status, VerifyStatus::Match);
        assert_eq!(out.rows[1].manifest, "002.sha256");
        let checks = out.checks.as_ref().unwrap();
        assert_eq!(checks.passed, 2);
        assert_eq!(checks.blocked(), 0);

        // 清单各自从所在目录解析相对路径的条目
        let d1 = dir.join("sub1");
        let d2 = dir.join("sub2");
        fs::create_dir_all(&d1).unwrap();
        fs::create_dir_all(&d2).unwrap();
        fs::write(d1.join("data.bin"), b"alpha").unwrap();
        fs::write(d2.join("data.bin"), b"beta").unwrap();
        let ha = hash_bytes(b"alpha", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let hb = hash_bytes(b"beta", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let s1 = d1.join("data.sha256");
        let s2 = d2.join("data.sha256");
        fs::write(&s1, format!("{}  data.bin\n", ha)).unwrap();
        fs::write(&s2, format!("{}  data.bin\n", hb)).unwrap();
        let out = run_verify_manifests_job(&[s1, s2], &[], 4096, 2, &cancel, &|_| {});
        assert_eq!(out.rows.len(), 2);
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[1].status, VerifyStatus::Match);

        // 其中一份清单被改错 → 仅对应行失败，另一份仍匹配
        let wrong = "0".repeat(64);
        fs::write(&m2, format!("{}  002\n", wrong)).unwrap();
        let out = run_verify_manifests_job(&[m1, m2], &[], 4096, 2, &cancel, &|_| {});
        assert!(out.error.is_none());
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[1].status, VerifyStatus::Mismatch);

        // 汇总输入检查计数：第二份清单含路径越界条目
        let bad = dir.join("003.sha256");
        fs::write(&bad, format!("{}  ../evil.bin\n", wrong)).unwrap();
        let out = run_verify_manifests_job(&[dir.join("001.sha256"), bad], &[], 4096, 1, &cancel, &|_| {});
        let checks = out.checks.as_ref().unwrap();
        assert_eq!(checks.traversal, 1);
        assert_eq!(checks.passed, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_manifest_and_targets_must_correspond() {
        let dir = tmp_dir("verifycorr");
        let f1 = dir.join("001");
        let f2 = dir.join("002");
        fs::write(&f1, b"one").unwrap();
        fs::write(&f2, b"two").unwrap();
        let h1 = hash_bytes(b"one", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let h2 = hash_bytes(b"two", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let m1 = dir.join("001.sha256");
        let m2 = dir.join("002.sha256");
        fs::write(&m1, format!("{}  001\n", h1)).unwrap();
        fs::write(&m2, format!("{}  002\n", h2)).unwrap();
        let cancel = AtomicBool::new(false);

        // 多份清单但只选了 001 目标：002 的条目不能从清单目录直接通过
        let out = run_verify_manifests_job(
            &[m1.clone(), m2.clone()],
            &[f1.clone()],
            4096,
            2,
            &cancel,
            &|_| {},
        );
        assert!(out.error.is_none());
        assert_eq!(out.rows.len(), 2);
        assert_eq!(out.rows[0].file, "001");
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[1].file, "002");
        assert_eq!(out.rows[1].status, VerifyStatus::Error);
        assert_eq!(out.rows[1].reason.as_deref(), Some("文件缺失"));

        // 清单与目标完全对应：全部匹配
        let out = run_verify_manifests_job(
            &[m1.clone(), m2.clone()],
            &[f1.clone(), f2.clone()],
            4096,
            2,
            &cancel,
            &|_| {},
        );
        assert_eq!(out.rows.len(), 2);
        assert!(out.rows.iter().all(|r| r.status == VerifyStatus::Match));

        // 只有 001.sha256 却多选了 002 目标：002 必须报错而不是被忽略
        let out = run_verify_manifests_job(
            &[m1.clone()],
            &[f1.clone(), f2.clone()],
            4096,
            2,
            &cancel,
            &|_| {},
        );
        assert!(out.error.is_none());
        assert_eq!(out.rows.len(), 2);
        assert_eq!(out.rows[0].file, "001");
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[1].file, "002");
        assert_eq!(out.rows[1].status, VerifyStatus::Error);
        assert_eq!(out.rows[1].reason.as_deref(), Some("清单未包含"));

        // 未选择目标文件时保持原有行为：按清单同目录解析
        let out = run_verify_manifests_job(&[m1, m2], &[], 4096, 2, &cancel, &|_| {});
        assert_eq!(out.rows.len(), 2);
        assert!(out.rows.iter().all(|r| r.status == VerifyStatus::Match));

        // 带相对子目录的条目与所选目标逐级匹配
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let data = sub.join("data.bin");
        fs::write(&data, b"alpha").unwrap();
        let hs = hash_bytes(b"alpha", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let ms = dir.join("data.sha256");
        fs::write(&ms, format!("{}  sub/data.bin\n", hs)).unwrap();
        let out = run_verify_manifests_job(&[ms], &[data], 4096, 1, &cancel, &|_| {});
        assert_eq!(out.rows.len(), 1);
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_value_job_matches_and_mismatches() {
        let dir = tmp_dir("verifyval");
        let a = dir.join("a.bin");
        fs::write(&a, b"abc").unwrap();
        let good = hash_bytes(b"abc", &[Algo::Md5]).get(&Algo::Md5).unwrap().clone();
        let cancel = AtomicBool::new(false);

        let out = run_verify_value_job(&good.to_uppercase(), Algo::Md5, &[a.clone()], 4096, 1, &cancel, &|_| {});
        assert!(out.error.is_none());
        assert_eq!(out.rows.len(), 1);
        assert_eq!(out.rows[0].status, VerifyStatus::Match);
        assert_eq!(out.rows[0].manifest, "manual");
        assert_eq!(out.rows[0].expect, good);

        let bad = "0".repeat(32);
        let out = run_verify_value_job(&bad, Algo::Md5, &[a.clone()], 4096, 1, &cancel, &|_| {});
        assert_eq!(out.rows[0].status, VerifyStatus::Mismatch);
        assert!(out.rows[0].actual.is_some());

        let out = run_verify_value_job("zz", Algo::Md5, &[a], 4096, 1, &cancel, &|_| {});
        assert!(out.error.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_info_counts_lines_and_checks() {
        let dir = tmp_dir("info");
        let p = dir.join("LIST.sha256");
        fs::write(&p, "not-valid\n").unwrap();
        let info = load_manifest_inner(&p).unwrap();
        assert_eq!(info.name, "LIST.sha256");
        assert_eq!(info.lines, 1);
        assert_eq!(info.entries, 0);
        assert!(info.checks.format >= 1);
        assert!(load_manifest_inner(&dir.join("nope")).is_err());
        let txt = dir.join("LIST.TXT");
        fs::write(&txt, format!("{}  a\n", hash_bytes(b"a", &[Algo::Sha256]).get(&Algo::Sha256).unwrap())).unwrap();
        assert_eq!(load_manifest_inner(&txt).unwrap().entries, 1);
        let bin = dir.join("blob.bin");
        fs::write(&bin, "not-a-manifest").unwrap();
        assert!(load_manifest_inner(&bin).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_job_rejects_unsupported_extension_without_reading() {
        let dir = tmp_dir("badext");
        let bin = dir.join("blob.bin");
        fs::write(&bin, "not-a-manifest").unwrap();
        let cancel = AtomicBool::new(false);
        let out = run_verify_manifest_job(&bin, &[], 4096, 1, &cancel, &|_| {});
        assert!(out.error.is_some());
        assert!(out.rows.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
