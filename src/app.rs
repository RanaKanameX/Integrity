//! 应用状态与业务动作（GPUI 视图状态；渲染在 `view.rs`）。
//!
//! 行为与旧版 Tauri 前端一一对应：计算与校验各自独立的文件选择、后台任务与
//! 进度轮询、取消、历史写入、清单导出（按文件单独导出 / 整批完整导出）、
//! 设置持久化与主题跟随系统。

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FocusHandle, PathPromptOptions, SharedString, Subscription,
    Window, WindowAppearance,
};
use integrity::hash::Algo;
use integrity::i18n::{self, t};
use integrity::manifest;
use integrity::model::{self, Lang, Settings, TaskResult, ThemeMode, VerifyRow};
use integrity::ops::{self, CalcOutcome, CalcProgress, ManifestInfo, VerifyOutcome, VerifyProgress};
use integrity::{Checks, FileItem, HistoryDetail, HistoryItem};

use crate::input::{HexInput, HexInputChanged};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectKind {
    ExportAlgo,
    ChunkCalc,
    ChunkAbout,
    Threads,
}

pub enum Modal {
    None,
    CalcDetail(TaskResult),
    VerifyDetail(VerifyRow),
    Export,
}

pub struct CalcState {
    pub files: Vec<FileItem>,
    /// 已选算法（保持选择顺序，供计算任务与提示使用）。
    pub algos: Vec<Algo>,
    pub tasks: Vec<TaskResult>,
    pub focus_id: Option<u64>,
    pub hero_algo: Option<Algo>,
    pub running: bool,
    pub error: Option<String>,
    pub pending_algos: Vec<Algo>,
    pub progress: Option<CalcProgress>,
    /// 用户上次在导出下拉中选择的算法（若仍可用则沿用）。
    pub export_algo: Option<Algo>,
}

impl CalcState {
    fn new() -> Self {
        Self {
            files: Vec::new(),
            algos: Algo::ALL.to_vec(),
            tasks: Vec::new(),
            focus_id: None,
            hero_algo: None,
            running: false,
            error: None,
            pending_algos: Vec::new(),
            progress: None,
            export_algo: None,
        }
    }
}

pub struct VerifyState {
    pub manifests: Vec<ManifestInfo>,
    pub targets: Vec<FileItem>,
    pub rows: Vec<VerifyRow>,
    pub checks: Option<Checks>,
    pub running: bool,
    pub manual: bool,
}

impl VerifyState {
    fn new() -> Self {
        Self {
            manifests: Vec::new(),
            targets: Vec::new(),
            rows: Vec::new(),
            checks: None,
            running: false,
            manual: false,
        }
    }
}

pub struct IntegrityApp {
    pub settings: Settings,
    pub system_dark: bool,
    pub page: usize,
    pub status_left: String,
    pub toast: Option<String>,
    pub toast_seq: u64,
    pub calc: CalcState,
    pub verify: VerifyState,
    pub history: Vec<HistoryItem>,
    pub hist_sel: HashSet<u64>,
    pub modal: Modal,
    pub open_select: Option<SelectKind>,
    pub drag_active: bool,
    pub exp_input: Entity<HexInput>,
    pub exp_algo: Algo,
    pub root_focus: FocusHandle,
    calc_seq: u64,
    verify_seq: u64,
    calc_cancel: Option<Arc<AtomicBool>>,
    verify_cancel: Option<Arc<AtomicBool>>,
    _subscriptions: Vec<Subscription>,
}

impl IntegrityApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut settings = Settings::load();
        if settings.chunk == 0 {
            settings.chunk = 512 * 1024;
        }
        if settings.threads == 0 {
            settings.threads = 4;
        }
        let system_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let lang = settings.lang;
        let algo = Algo::Sha256;
        let placeholder = i18n::exp_placeholder(lang, algo.hex_len());
        let dark = match settings.theme {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => system_dark,
        };
        let exp_input = cx.new(|cx| HexInput::new(algo.hex_len(), &placeholder, dark, cx));
        let input_sub = cx.subscribe(
            &exp_input,
            |_app: &mut Self, _input, _ev: &HexInputChanged, cx| {
                cx.notify();
            },
        );
        let appear_sub = cx.observe_window_appearance(window, |this, window, cx| {
            this.system_dark = matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            );
            let dark = this.dark();
            this.exp_input
                .update(cx, |input, cx| input.set_dark(dark, cx));
            cx.notify();
        });
        let history = model::load_history();
        let mut calc = CalcState::new();
        calc.algos = settings.restored_calc_algos();
        Self {
            status_left: t(lang, "ready").to_string(),
            settings,
            system_dark,
            page: 0,
            toast: None,
            toast_seq: 0,
            calc,
            verify: VerifyState::new(),
            history,
            hist_sel: HashSet::new(),
            modal: Modal::None,
            open_select: None,
            drag_active: false,
            exp_input,
            exp_algo: algo,
            root_focus: cx.focus_handle(),
            calc_seq: 0,
            verify_seq: 0,
            calc_cancel: None,
            verify_cancel: None,
            _subscriptions: vec![input_sub, appear_sub],
        }
    }

    pub fn lang(&self) -> Lang {
        self.settings.lang
    }

    pub fn dark(&self) -> bool {
        match self.settings.theme {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => self.system_dark,
        }
    }

    pub fn save_settings(&self) {
        let _ = self.settings.save();
    }

    pub fn show_toast(&mut self, msg: String, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some(msg);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1800))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.toast_seq == seq {
                    app.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn reload_history(&mut self) {
        self.history = model::load_history();
    }

    // ---------- 设置 / 页面 ----------

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.settings.theme = mode;
        self.save_settings();
        let dark = self.dark();
        self.exp_input
            .update(cx, |input, cx| input.set_dark(dark, cx));
        cx.notify();
    }

    pub fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.lang = lang;
        self.save_settings();
        let len = self.exp_algo.hex_len();
        let ph = i18n::exp_placeholder(lang, len);
        let dark = self.dark();
        self.exp_input
            .update(cx, |input, cx| input.set_limits(len, &ph, dark, window, cx));
        self.status_left = t(lang, i18n::page_key(self.page)).to_string();
        cx.notify();
    }

    pub fn set_default_algo(&mut self, algo: Algo, cx: &mut Context<Self>) {
        self.settings.default_algo = algo;
        self.save_settings();
        cx.notify();
    }

    pub fn set_remember_calc_algos(&mut self, on: bool, cx: &mut Context<Self>) {
        self.settings.remember_calc_algos = on;
        if on {
            self.settings.last_calc_algos = self.calc.algos.clone();
        } else {
            self.settings.last_calc_algos.clear();
        }
        self.save_settings();
        cx.notify();
    }

    pub fn set_chunk(&mut self, chunk: usize, cx: &mut Context<Self>) {
        self.settings.chunk = chunk;
        self.save_settings();
        cx.notify();
    }

    pub fn set_threads(&mut self, threads: usize, cx: &mut Context<Self>) {
        self.settings.threads = threads;
        self.save_settings();
        cx.notify();
    }

    pub fn set_exp_algo(&mut self, algo: Algo, window: &mut Window, cx: &mut Context<Self>) {
        self.exp_algo = algo;
        let len = algo.hex_len();
        let ph = i18n::exp_placeholder(self.settings.lang, len);
        let dark = self.dark();
        self.exp_input
            .update(cx, |input, cx| input.set_limits(len, &ph, dark, window, cx));
        cx.notify();
    }

    pub fn switch_page(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.page = idx;
        self.open_select = None;
        if idx == 2 {
            self.reload_history();
        }
        self.status_left = t(self.lang(), i18n::page_key(idx)).to_string();
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.modal, Modal::None) {
            self.modal = Modal::None;
            cx.notify();
        } else if self.open_select.is_some() {
            self.open_select = None;
            cx.notify();
        }
    }

    // ---------- 计算 ----------

    fn focused_task(&self) -> Option<&TaskResult> {
        self.calc
            .focus_id
            .and_then(|id| self.calc.tasks.iter().find(|x| x.id == id))
    }

    pub fn task_for_file(&self, f: &FileItem) -> Option<&TaskResult> {
        self.calc
            .tasks
            .iter()
            .find(|x| x.id == f.id)
            .or_else(|| self.calc.tasks.iter().find(|x| x.file.path == f.path))
            .or_else(|| self.calc.tasks.iter().find(|x| x.file.name == f.name))
    }

    pub fn file_is_focused(&self, f: &FileItem) -> bool {
        match self.focused_task() {
            Some(t) => {
                t.id == f.id || t.file.path == f.path || t.file.name == f.name
            }
            None => false,
        }
    }

    pub fn hero_algo_for(&self, task: &TaskResult) -> Algo {
        if let Some(h) = self.calc.hero_algo {
            if task.algos.contains(&h) {
                return h;
            }
        }
        if task.algos.contains(&self.settings.default_algo) {
            self.settings.default_algo
        } else {
            task.algos.first().copied().unwrap_or(Algo::Sha256)
        }
    }

    pub fn available_export_algos(&self) -> Vec<Algo> {
        Algo::ALL
            .iter()
            .copied()
            .filter(|a| self.calc.tasks.iter().any(|x| x.hashes.contains_key(a)))
            .collect()
    }

    pub fn export_algo_now(&self) -> Option<Algo> {
        let available = self.available_export_algos();
        if available.is_empty() {
            return None;
        }
        if let Some(prev) = self.calc.export_algo {
            if available.contains(&prev) {
                return Some(prev);
            }
        }
        if available.contains(&self.settings.default_algo) {
            return Some(self.settings.default_algo);
        }
        available.first().copied()
    }

    pub fn add_calc_files(&mut self, items: Vec<FileItem>, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        let lang = self.lang();
        let n = items.len();
        self.calc.files.extend(items);
        self.calc.tasks.clear();
        self.calc.error = None;
        self.calc.focus_id = None;
        self.calc.hero_algo = None;
        self.status_left = format!("{} {}", t(lang, "filesN"), n);
        cx.notify();
    }

    pub fn pick_calc_files(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Integrity")),
        });
        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                let items = ops::file_items(paths, &[]);
                let _ = this.update(cx, |app, cx| app.add_calc_files(items, cx));
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                let _ = this.update(cx, |app, cx| app.show_toast(e.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    pub fn calc_remove_all(&mut self, cx: &mut Context<Self>) {
        self.calc.files.clear();
        self.calc.tasks.clear();
        self.calc.error = None;
        self.calc.focus_id = None;
        self.calc.hero_algo = None;
        cx.notify();
    }

    pub fn calc_clear(&mut self, cx: &mut Context<Self>) {
        self.calc.files.clear();
        self.calc.tasks.clear();
        self.calc.error = None;
        self.calc.focus_id = None;
        self.calc.hero_algo = None;
        self.calc.progress = None;
        self.status_left = t(self.lang(), "ready").to_string();
        cx.notify();
    }

    pub fn calc_remove_file(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.calc.files.len() {
            self.calc.files.remove(idx);
        }
        if self.calc.files.is_empty() {
            self.calc.tasks.clear();
        }
        cx.notify();
    }

    pub fn toggle_algo(&mut self, a: Algo, cx: &mut Context<Self>) {
        if let Some(pos) = self.calc.algos.iter().position(|x| *x == a) {
            if self.calc.algos.len() > 1 {
                self.calc.algos.remove(pos);
            }
        } else {
            self.calc.algos.push(a);
        }
        if self.settings.remember_calc_algos {
            self.settings.last_calc_algos = self.calc.algos.clone();
            self.save_settings();
        }
        cx.notify();
    }

    pub fn set_focus(&mut self, fid: u64, cx: &mut Context<Self>) {
        let f = self.calc.files.iter().find(|x| x.id == fid).cloned();
        let task_id = self
            .calc
            .tasks
            .iter()
            .find(|x| x.id == fid)
            .map(|x| x.id)
            .or_else(|| f.as_ref().and_then(|f| self.task_for_file(f)).map(|t| t.id));
        self.calc.focus_id = Some(task_id.unwrap_or(fid));
        self.calc.hero_algo = None;
        cx.notify();
    }

    fn commit_tasks(&mut self, tasks: Vec<TaskResult>, algos: &[Algo]) {
        let prev = self.focused_task().cloned();
        let prev_file = self
            .calc
            .files
            .iter()
            .find(|f| Some(f.id) == self.calc.focus_id)
            .cloned();
        let old_focus = self.calc.focus_id;
        self.calc.tasks = tasks;
        let keep_id = prev
            .as_ref()
            .and_then(|p| {
                self.calc
                    .tasks
                    .iter()
                    .find(|x| x.file.path == p.file.path)
                    .or_else(|| self.calc.tasks.iter().find(|x| x.file.name == p.file.name))
                    .map(|x| x.id)
            })
            .or_else(|| {
                prev_file
                    .as_ref()
                    .and_then(|f| self.task_for_file(f))
                    .map(|t| t.id)
            })
            .or_else(|| {
                old_focus.and_then(|id| {
                    self.calc
                        .tasks
                        .iter()
                        .find(|x| x.id == id)
                        .map(|x| x.id)
                })
            });
        self.calc.focus_id = keep_id.or_else(|| self.calc.tasks.first().map(|t| t.id));
        self.calc.hero_algo = if algos.contains(&self.settings.default_algo) {
            Some(self.settings.default_algo)
        } else {
            algos.first().copied()
        };
    }

    pub fn start_calc(&mut self, cx: &mut Context<Self>) {
        if self.calc.running {
            if let Some(c) = &self.calc_cancel {
                c.store(true, Ordering::SeqCst);
            }
            return;
        }
        if self.calc.files.is_empty() {
            self.pick_calc_files(cx);
            return;
        }
        self.calc.running = true;
        self.calc.error = None;
        self.calc.pending_algos = self.calc.algos.clone();
        let paths: Vec<std::path::PathBuf> = self.calc.files.iter().map(|f| f.path.clone()).collect();
        let ids: Vec<u64> = self.calc.files.iter().map(|f| f.id).collect();
        let algos = self.calc.pending_algos.clone();
        let chunk = self.settings.chunk.max(1);
        self.calc_seq = self.calc_seq.wrapping_add(1);
        let seq = self.calc_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.calc_cancel = Some(cancel.clone());
        let progress: Arc<Mutex<Option<CalcProgress>>> = Arc::new(Mutex::new(None));
        let result: Arc<Mutex<Option<CalcOutcome>>> = Arc::new(Mutex::new(None));
        let (prog_bg, res_bg) = (progress.clone(), result.clone());
        cx.background_executor()
            .spawn(async move {
                let p = prog_bg.clone();
                let outcome = ops::run_calc_job(&paths, &ids, &algos, chunk, &cancel, &|cp| {
                    *p.lock().unwrap() = Some(cp);
                });
                if outcome.error.is_none() && !outcome.tasks.is_empty() {
                    ops::record_tasks_history(&outcome.tasks);
                }
                *res_bg.lock().unwrap() = Some(outcome);
            })
            .detach();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let p = progress.lock().unwrap().take();
            let r = result.lock().unwrap().take();
            let mut finished = false;
            let updated = this.update(cx, |app, cx| {
                if app.calc_seq != seq {
                    finished = true;
                    return;
                }
                if let Some(p) = p {
                    app.calc_tick_status(&p);
                    app.calc.progress = Some(p);
                    cx.notify();
                }
                if let Some(out) = r {
                    app.apply_calc_outcome(out, cx);
                    finished = true;
                }
            });
            if updated.is_err() || finished {
                break;
            }
        })
        .detach();
        cx.notify();
    }

    fn calc_tick_status(&mut self, p: &CalcProgress) {
        let lang = self.lang();
        let pct = if p.total > 0 {
            ((p.read as f64 / p.total as f64) * 100.0).round().min(100.0) as u32
        } else {
            100
        };
        self.status_left = format!("{} {}%", t(lang, "calculating"), pct);
    }

    fn apply_calc_outcome(&mut self, out: CalcOutcome, cx: &mut Context<Self>) {
        self.calc.running = false;
        self.calc.progress = None;
        let lang = self.lang();
        if let Some(err) = out.error {
            self.calc.error = Some(err.clone());
            self.status_left = err;
            cx.notify();
            return;
        }
        if out.canceled {
            self.status_left = t(lang, "canceled").to_string();
            cx.notify();
            return;
        }
        let algos = if !self.calc.pending_algos.is_empty() {
            self.calc.pending_algos.clone()
        } else {
            self.calc.algos.clone()
        };
        self.commit_tasks(out.tasks, &algos);
        self.status_left = format!(
            "{} · {} {}",
            t(lang, "calcDone"),
            self.calc.tasks.len(),
            t(lang, "filesN")
        );
        self.reload_history();
        cx.notify();
    }

    // ---------- 导出 ----------

    pub fn export_clicked(&mut self, cx: &mut Context<Self>) {
        if self.calc.tasks.is_empty() {
            return;
        }
        let Some(algo) = self.export_algo_now() else {
            return;
        };
        if self.calc.tasks.len() == 1 {
            self.export_whole_prompt(algo, cx);
        } else {
            self.open_select = None;
            self.modal = Modal::Export;
            cx.notify();
        }
    }

    pub fn export_whole_prompt(&mut self, algo: Algo, cx: &mut Context<Self>) {
        let lang = self.lang();
        let tasks = self.calc.tasks.clone();
        let text = ops::batch_export_text(&tasks, algo);
        if text.trim().is_empty() {
            self.show_toast(t(lang, "noAlgoResult").to_string(), cx);
            return;
        }
        let (dir, name) = if tasks.len() == 1 {
            (
                ops::default_save_dir(&tasks[0].file.path),
                ops::manifest_file_name_for(&tasks[0].file.name, algo),
            )
        } else {
            (ops::current_save_dir(), algo.manifest_name().to_string())
        };
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(path))) => {
                let res = std::fs::write(&path, text.as_bytes());
                let msg = match res {
                    Ok(_) => {
                        let base = path
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.to_string_lossy().into_owned());
                        format!("{} {}", t(lang, "exported"), base)
                    }
                    Err(e) => e.to_string(),
                };
                let _ = this.update(cx, |app, cx| app.show_toast(msg, cx));
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                let _ = this.update(cx, |app, cx| app.show_toast(e.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    pub fn export_by_file_prompt(&mut self, cx: &mut Context<Self>) {
        let lang = self.lang();
        if self.calc.tasks.is_empty() {
            return;
        }
        let Some(algo) = self.export_algo_now() else {
            return;
        };
        let exports = ops::per_file_exports(&self.calc.tasks, algo);
        if exports.is_empty() {
            self.show_toast(t(lang, "noAlgoResult").to_string(), cx);
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Integrity")),
        });
        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                if let Some(dir) = paths.first() {
                    let msg = match ops::write_export_dir(dir, &exports) {
                        Ok(n) => i18n::exported_manifests(lang, n),
                        Err(e) => e,
                    };
                    let _ = this.update(cx, |app, cx| app.show_toast(msg, cx));
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                let _ = this.update(cx, |app, cx| app.show_toast(e.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    // ---------- 校验 ----------

    pub fn pick_manifest(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Integrity")),
        });
        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |app, cx| app.load_manifest_paths(&paths, cx));
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                let _ = this.update(cx, |app, cx| app.show_toast(e.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    /// 批量载入清单（可多选/同时拖入多份）：合法的全部保留并合并输入检查计数。
    pub fn load_manifest_paths(
        &mut self,
        paths: &[std::path::PathBuf],
        cx: &mut Context<Self>,
    ) {
        let lang = self.lang();
        let mut infos = Vec::new();
        let mut first_err: Option<String> = None;
        for path in paths {
            // 先按扩展名拦截，避免误选大文件时整体读入阻塞界面。
            if !manifest::has_manifest_extension(path) {
                if first_err.is_none() {
                    first_err = Some(t(lang, "badManifestExt").to_string());
                }
                continue;
            }
            match ops::load_manifest_inner(path) {
                Ok(info) => infos.push(info),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        if infos.is_empty() {
            if let Some(e) = first_err {
                self.show_toast(e, cx);
            }
            return;
        }
        self.status_left = if infos.len() == 1 {
            format!("{} · {}", t(lang, "manifest"), infos[0].name)
        } else {
            format!("{} {}", infos.len(), t(lang, "manifests"))
        };
        let mut checks = Checks::default();
        for info in &infos {
            checks.merge(&info.checks);
        }
        self.verify.checks = Some(checks);
        self.verify.manifests = infos;
        cx.notify();
        if let Some(e) = first_err {
            self.show_toast(e, cx);
        }
    }

    pub fn pick_targets(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Integrity")),
        });
        cx.spawn(async move |this, cx| match rx.await {
            Ok(Ok(Some(paths))) => {
                let items = ops::file_items(paths, &[]);
                let _ = this.update(cx, |app, cx| {
                    if !items.is_empty() {
                        app.verify.targets.extend(items);
                        cx.notify();
                    }
                });
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => {
                let _ = this.update(cx, |app, cx| app.show_toast(e.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    pub fn verify_remove_manifest(&mut self, cx: &mut Context<Self>) {
        self.verify.manifests.clear();
        self.verify.checks = None;
        cx.notify();
    }

    pub fn verify_remove_targets(&mut self, cx: &mut Context<Self>) {
        self.verify.targets.clear();
        cx.notify();
    }

    pub fn verify_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.verify.manifests.clear();
        self.verify.targets.clear();
        self.verify.rows.clear();
        self.verify.checks = None;
        self.verify.manual = false;
        self.exp_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.status_left = t(self.lang(), "ready").to_string();
        cx.notify();
    }

    pub fn start_verify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.verify.running {
            if let Some(c) = &self.verify_cancel {
                c.store(true, Ordering::SeqCst);
            }
            return;
        }
        let manual = self.exp_input.read(cx).value().trim().to_string();
        let algo = self.exp_algo;
        let chunk = self.settings.chunk.max(1);
        let threads = self.settings.threads.max(1);
        let targets: Vec<std::path::PathBuf> =
            self.verify.targets.iter().map(|t| t.path.clone()).collect();

        if !manual.is_empty() {
            if manual.len() != algo.hex_len() {
                self.show_toast(t(self.lang(), "badHash").to_string(), cx);
                return;
            }
            if targets.is_empty() {
                self.pick_targets(cx);
                return;
            }
            self.verify.running = true;
            self.verify.manual = true;
            self.verify_seq = self.verify_seq.wrapping_add(1);
            let seq = self.verify_seq;
            let cancel = Arc::new(AtomicBool::new(false));
            self.verify_cancel = Some(cancel.clone());
            let progress: Arc<Mutex<Option<VerifyProgress>>> = Arc::new(Mutex::new(None));
            let result: Arc<Mutex<Option<VerifyOutcome>>> = Arc::new(Mutex::new(None));
            let (prog_bg, res_bg) = (progress.clone(), result.clone());
            cx.background_executor()
                .spawn(async move {
                    let p = prog_bg.clone();
                    let out = ops::run_verify_value_job(
                        &manual,
                        algo,
                        &targets,
                        chunk,
                        threads,
                        &cancel,
                        &|vp| {
                            *p.lock().unwrap() = Some(vp);
                        },
                    );
                    if !out.canceled {
                        ops::record_rows_history(&out.rows);
                    }
                    *res_bg.lock().unwrap() = Some(out);
                })
                .detach();
            self.spawn_verify_poll(seq, progress, result, cx);
            cx.notify();
            return;
        }

        self.verify.manual = false;
        let manifest_paths: Vec<std::path::PathBuf> = self
            .verify
            .manifests
            .iter()
            .map(|m| std::path::PathBuf::from(&m.path))
            .collect();
        if manifest_paths.is_empty() {
            self.pick_manifest(cx);
            return;
        }
        self.verify.running = true;
        self.verify_seq = self.verify_seq.wrapping_add(1);
        let seq = self.verify_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.verify_cancel = Some(cancel.clone());
        let progress: Arc<Mutex<Option<VerifyProgress>>> = Arc::new(Mutex::new(None));
        let result: Arc<Mutex<Option<VerifyOutcome>>> = Arc::new(Mutex::new(None));
        let (prog_bg, res_bg) = (progress.clone(), result.clone());
        cx.background_executor()
            .spawn(async move {
                let p = prog_bg.clone();
                let out = ops::run_verify_manifests_job(
                    &manifest_paths,
                    &targets,
                    chunk,
                    threads,
                    &cancel,
                    &|vp| {
                        *p.lock().unwrap() = Some(vp);
                    },
                );
                if !out.canceled {
                    ops::record_rows_history(&out.rows);
                }
                *res_bg.lock().unwrap() = Some(out);
            })
            .detach();
        self.spawn_verify_poll(seq, progress, result, cx);
        cx.notify();
        let _ = window;
    }

    fn spawn_verify_poll(
        &mut self,
        seq: u64,
        progress: Arc<Mutex<Option<VerifyProgress>>>,
        result: Arc<Mutex<Option<VerifyOutcome>>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let p = progress.lock().unwrap().take();
            let r = result.lock().unwrap().take();
            let mut finished = false;
            let updated = this.update(cx, |app, cx| {
                if app.verify_seq != seq {
                    finished = true;
                    return;
                }
                if let Some(p) = p {
                    app.verify_tick_status(&p);
                    cx.notify();
                }
                if let Some(out) = r {
                    app.apply_verify_outcome(out, cx);
                    finished = true;
                }
            });
            if updated.is_err() || finished {
                break;
            }
        })
        .detach();
    }

    fn verify_tick_status(&mut self, p: &VerifyProgress) {
        let lang = self.lang();
        self.status_left = format!("{} {}/{}", t(lang, "verifying"), p.done, p.total);
    }

    fn apply_verify_outcome(&mut self, out: VerifyOutcome, cx: &mut Context<Self>) {
        self.verify.running = false;
        let lang = self.lang();
        if let Some(err) = out.error {
            self.status_left = err;
            cx.notify();
            return;
        }
        self.verify.rows = out.rows;
        if let Some(c) = out.checks {
            self.verify.checks = Some(c);
        }
        let mut m = 0usize;
        let mut mm = 0usize;
        let mut e = 0usize;
        for r in &self.verify.rows {
            match r.status {
                model::VerifyStatus::Match => m += 1,
                model::VerifyStatus::Mismatch => mm += 1,
                model::VerifyStatus::Error => e += 1,
            }
        }
        self.status_left = if out.canceled {
            t(lang, "canceled").to_string()
        } else {
            format!(
                "{} · {} {} · {} {} · {} {}",
                t(lang, "verifyDone"),
                t(lang, "match"),
                m,
                t(lang, "mismatch"),
                mm,
                t(lang, "error"),
                e
            )
        };
        self.reload_history();
        cx.notify();
    }

    // ---------- 历史 ----------

    pub fn history_toggle_select_all(&mut self, cx: &mut Context<Self>) {
        let total = self.history.len();
        let n = self.hist_sel.len();
        if total > 0 && n == total {
            self.hist_sel.clear();
        } else {
            self.hist_sel = self.history.iter().map(|h| h.id).collect();
        }
        cx.notify();
    }

    pub fn history_toggle_one(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.hist_sel.remove(&id) {
            self.hist_sel.insert(id);
        }
        cx.notify();
    }

    pub fn history_delete_selected(&mut self, cx: &mut Context<Self>) {
        let n = self.hist_sel.len();
        if n == 0 {
            return;
        }
        let sel = self.hist_sel.clone();
        let mut hist = model::load_history();
        hist.retain(|h| !sel.contains(&h.id));
        let _ = model::save_history(&hist);
        self.history = hist;
        self.hist_sel.clear();
        self.show_toast(i18n::deleted_items(self.lang(), n), cx);
    }

    pub fn history_clear_all(&mut self, cx: &mut Context<Self>) {
        let n = self.history.len();
        let _ = model::save_history(&[]);
        self.history.clear();
        self.hist_sel.clear();
        self.show_toast(i18n::cleared_items(self.lang(), n), cx);
    }

    pub fn open_history_detail(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(h) = self.history.iter().find(|h| h.id == id) {
            self.modal = match &h.detail {
                HistoryDetail::Calc(t) => Modal::CalcDetail(t.clone()),
                HistoryDetail::Verify(r) => Modal::VerifyDetail(r.clone()),
            };
            cx.notify();
        }
    }

    pub fn modal_copy_text(&self) -> String {
        match &self.modal {
            Modal::CalcDetail(t) => t
                .algos
                .iter()
                .map(|a| format!("{}  {}", a.name(), t.hash(*a).unwrap_or("")))
                .collect::<Vec<_>>()
                .join("\n"),
            Modal::VerifyDetail(r) => r.expect.clone(),
            _ => String::new(),
        }
    }

    // ---------- 拖放 ----------

    pub fn handle_drop(
        &mut self,
        paths: &[std::path::PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag_active = false;
        if paths.is_empty() {
            return;
        }
        let pos = window.mouse_position();
        let vs = window.viewport_size();
        let (pw, ph) = (f32::from(vs.width), f32::from(vs.height));
        let (x, y) = (f32::from(pos.x), f32::from(pos.y));
        if x < 244.0 || x > pw || y < 44.0 || y > ph - 30.0 {
            cx.notify();
            return;
        }
        match self.page {
            0 => {
                let items = ops::file_items(paths.to_vec(), &[]);
                self.add_calc_files(items, cx);
            }
            1 => {
                let mid = 244.0 + (pw - 244.0) / 2.0;
                if x < mid {
                    self.load_manifest_paths(paths, cx);
                } else {
                    let items = ops::file_items(paths.to_vec(), &[]);
                    if !items.is_empty() {
                        self.verify.targets.extend(items);
                        cx.notify();
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }
}

