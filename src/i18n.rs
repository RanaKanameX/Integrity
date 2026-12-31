//! 界面文案表（中文 / English）与常用动态文案拼装。
//!
//! 与旧版前端 `I18N` 表保持一一对应，并补充导出方式选择相关文案。

use crate::hash::Algo;
use crate::model::{Lang, ThemeMode};

/// 界面文案。找不到时回落到中文，再回落到 key 本身。
pub fn t(lang: Lang, key: &'static str) -> &'static str {
    match lang {
        Lang::Zh => zh(key).unwrap_or(key),
        Lang::En => en(key).or_else(|| zh(key)).unwrap_or(key),
    }
}

fn zh(key: &str) -> Option<&'static str> {
    Some(match key {
        "calc" => "计算",
        "verify" => "校验",
        "history" => "历史",
        "about" => "关于",
        "files" => "文件",
        "algos" => "算法",
        "chunk" => "分块",
        "result" => "结果",
        "inputChecks" => "输入检查",
        "manifest" => "清单",
        "manifests" => "份清单",
        "targets" => "目标文件",
        "theme" => "主题",
        "lang" => "语言",
        "defaultAlgo" => "默认主显示/导出算法",
        "rememberCalcAlgos" => "记忆上次算法",
        "on" => "开启",
        "off" => "关闭",
        "badManifestExt" => "仅支持 .sha256 / .sha1 / .sha512 / .md5 / .txt / .sums 清单文件",
        "chunkSize" => "分块大小",
        "threads" => "并发",
        "settings" => "设置",
        "aboutSec" => "关于",
        "expectedSec" => "预期值",
        "manual" => "手动输入",
        "badHash" => "摘要格式不符",
        "version" => "版本",
        "build" => "构建",
        "license" => "许可",
        "deps" => "依赖",
        "clear" => "清空",
        "clearHistory" => "清空历史",
        "exportList" => "导出清单",
        "selectAll" => "全选",
        "delSel" => "删除所选",
        "dropFile" => "选择或拖入文件",
        "dropManifest" => "拖放清单",
        "multi" => "可多选",
        "pickFiles" => "选择文件",
        "pickManifest" => "选择清单",
        "add" => "添加",
        "replace" => "更换",
        "calcBtn" => "计算",
        "cancel" => "取消",
        "verifyBtn" => "校验",
        "copy" => "复制",
        "detail" => "详细信息",
        "close" => "关闭",
        "noResult" => "无结果",
        "noRecord" => "无记录",
        "thFile" => "文件",
        "thAlgos" => "本次算法",
        "thDigest" => "摘要",
        "thStatus" => "状态",
        "thExpect" => "期望",
        "thActual" => "实测",
        "thType" => "类型",
        "thName" => "文件",
        "thResult" => "结果",
        "thTime" => "时间",
        "match" => "匹配",
        "mismatch" => "失败",
        "error" => "错误",
        "done" => "完成",
        "ready" => "就绪",
        "calcDone" => "计算完成",
        "verifyDone" => "校验完成",
        "calculating" => "计算中",
        "verifying" => "校验中",
        "canceled" => "已取消",
        "cTraversal" => "路径遍历",
        "cAbsolute" => "绝对路径",
        "cControl" => "控制字符",
        "cFmtEnc" => "格式与编码",
        "passed" => "通过",
        "blocked" => "拦截",
        "lines" => "行",
        "entries" => "条",
        "filesN" => "个文件",
        "threadsUnit" => "线程",
        "size" => "大小",
        "elapsed" => "耗时",
        "chunkK" => "分块",
        "read" => "读取",
        "modified" => "修改时间",
        "nameK" => "名称",
        "pathK" => "路径",
        "manifestK" => "清单",
        "expectK" => "期望",
        "actualK" => "实测",
        "resultK" => "结果",
        "reasonK" => "原因",
        "algoK" => "算法",
        "fileSec" => "文件",
        "calcSec" => "计算",
        "verifySec" => "校验",
        "detailTitle" => "详细信息",
        "copied" => "已复制",
        "copiedDigest" => "已复制摘要",
        "exported" => "已导出",
        "noAlgoResult" => "无可导出结果",
        "selected" => "已选",
        "items" => "项",
        "deleted" => "已删除",
        "cleared" => "已清空",
        "emptyFile" => "空文件",
        "rTraversal" => "路径越界",
        "rAbsolute" => "绝对路径",
        "rControl" => "控制字符",
        "rFormat" => "格式错误",
        "rEncoding" => "非法编码",
        "rEmptyName" => "空文件名",
        "rMissing" => "文件缺失",
        "rNotInManifest" => "清单未包含",
        "rChanged" => "文件在计算期间发生变化",
        "rReadFail" => "读取失败",
        "blocks" => "块",
        "themeSystem" => "跟随系统",
        "themeLight" => "浅色",
        "themeDark" => "深色",
        "exportTitle" => "导出清单",
        "exportByFile" => "按文件单独导出",
        "exportByFileDesc" => "每个文件生成一份包含对应校验值的清单，写入所选目录",
        "exportBatch" => "整批完整导出",
        "exportBatchDesc" => "全部校验值写入同一个清单文件",
        "exportDir" => "选择导出目录",
        _ => return None,
    })
}

fn en(key: &str) -> Option<&'static str> {
    Some(match key {
        "calc" => "Calc",
        "verify" => "Verify",
        "history" => "History",
        "about" => "About",
        "files" => "Files",
        "algos" => "Algorithms",
        "chunk" => "Chunk",
        "result" => "Results",
        "inputChecks" => "Input checks",
        "manifest" => "Manifest",
        "manifests" => "manifests",
        "targets" => "Target files",
        "theme" => "Theme",
        "lang" => "Language",
        "defaultAlgo" => "Default display/export algorithm",
        "rememberCalcAlgos" => "Remember last algorithms",
        "on" => "On",
        "off" => "Off",
        "badManifestExt" => "Only .sha256 / .sha1 / .sha512 / .md5 / .txt / .sums manifests are supported",
        "chunkSize" => "Chunk size",
        "threads" => "Threads",
        "settings" => "Settings",
        "aboutSec" => "About",
        "expectedSec" => "Expected value",
        "manual" => "Manual",
        "badHash" => "Invalid digest",
        "version" => "Version",
        "build" => "Build",
        "license" => "License",
        "deps" => "Dependencies",
        "clear" => "Clear",
        "clearHistory" => "Clear history",
        "exportList" => "Export manifest",
        "selectAll" => "Select all",
        "delSel" => "Delete selected",
        "dropFile" => "Select or drop files",
        "dropManifest" => "Drop manifest",
        "multi" => "multiple allowed",
        "pickFiles" => "Choose files",
        "pickManifest" => "Choose manifest",
        "add" => "Add",
        "replace" => "Replace",
        "calcBtn" => "Compute",
        "cancel" => "Cancel",
        "verifyBtn" => "Verify",
        "copy" => "Copy",
        "detail" => "Details",
        "close" => "Close",
        "noResult" => "No results",
        "noRecord" => "No records",
        "thFile" => "File",
        "thAlgos" => "Algorithms",
        "thDigest" => "Digest",
        "thStatus" => "Status",
        "thExpect" => "Expected",
        "thActual" => "Actual",
        "thType" => "Type",
        "thName" => "File",
        "thResult" => "Result",
        "thTime" => "Time",
        "match" => "Match",
        "mismatch" => "Mismatch",
        "error" => "Error",
        "done" => "Done",
        "ready" => "Ready",
        "calcDone" => "Compute finished",
        "verifyDone" => "Verify finished",
        "calculating" => "Computing",
        "verifying" => "Verifying",
        "canceled" => "Canceled",
        "cTraversal" => "Path traversal",
        "cAbsolute" => "Absolute path",
        "cControl" => "Control chars",
        "cFmtEnc" => "Format & encoding",
        "passed" => "Pass",
        "blocked" => "Blocked",
        "lines" => "lines",
        "entries" => "entries",
        "filesN" => "files",
        "threadsUnit" => "threads",
        "size" => "Size",
        "elapsed" => "Elapsed",
        "chunkK" => "Chunks",
        "read" => "Read",
        "modified" => "Modified",
        "nameK" => "Name",
        "pathK" => "Path",
        "manifestK" => "Manifest",
        "expectK" => "Expected",
        "actualK" => "Actual",
        "resultK" => "Result",
        "reasonK" => "Reason",
        "algoK" => "Algorithm",
        "fileSec" => "File",
        "calcSec" => "Compute",
        "verifySec" => "Verify",
        "detailTitle" => "Details",
        "copied" => "Copied",
        "copiedDigest" => "Digest copied",
        "exported" => "Exported",
        "noAlgoResult" => "Nothing to export",
        "selected" => "Selected",
        "items" => "items",
        "deleted" => "Deleted",
        "cleared" => "Cleared",
        "emptyFile" => "empty file",
        "rTraversal" => "path traversal",
        "rAbsolute" => "absolute path",
        "rControl" => "control characters",
        "rFormat" => "malformed line",
        "rEncoding" => "invalid encoding",
        "rEmptyName" => "empty name",
        "rMissing" => "file missing",
        "rNotInManifest" => "not in manifest",
        "rChanged" => "file changed during hashing",
        "rReadFail" => "read failed",
        "blocks" => "blocks",
        "themeSystem" => "System",
        "themeLight" => "Light",
        "themeDark" => "Dark",
        "exportTitle" => "Export manifest",
        "exportByFile" => "One manifest per file",
        "exportByFileDesc" => "Write a manifest with its own digest for each file into a chosen folder",
        "exportBatch" => "All in one manifest",
        "exportBatchDesc" => "Write every digest into a single manifest file",
        "exportDir" => "Choose export folder",
        _ => return None,
    })
}

/// 后端 `reason` 字符串 → 文案 key（旧版 `REASON_KEY`）。
pub fn reason_key(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "路径越界" => "rTraversal",
        "绝对路径" => "rAbsolute",
        "控制字符" => "rControl",
        "格式错误" => "rFormat",
        "非法编码" => "rEncoding",
        "空文件名" => "rEmptyName",
        "文件缺失" => "rMissing",
        "清单未包含" => "rNotInManifest",
        "已取消" => "canceled",
        "文件在计算期间发生变化" => "rChanged",
        _ => return None,
    })
}

/// 翻译后端原因；未知原因原样返回（旧版 `trReason`）。
pub fn tr_reason(lang: Lang, reason: &str) -> String {
    match reason_key(reason) {
        Some(k) => t(lang, k).to_string(),
        None => reason.to_string(),
    }
}

/// 「N 线程 / N thread(s)」（旧版 `fmtThreads`）。
pub fn fmt_threads(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Zh => format!("{} {}", n, t(lang, "threadsUnit")),
        Lang::En => {
            if n > 1 {
                format!("{} threads", n)
            } else {
                format!("{} thread", n)
            }
        }
    }
}

/// 预期值输入框占位符。
pub fn exp_placeholder(lang: Lang, len: usize) -> String {
    match lang {
        Lang::Zh => format!("{} 位十六进制", len),
        Lang::En => format!("{} hex chars", len),
    }
}

/// 「读取 1,234」/「Read 1,234」。
pub fn calc_progress_read(lang: Lang, read: u64) -> String {
    let n = crate::util::thousands(read);
    match lang {
        Lang::Zh => format!("{} {}", t(lang, "read"), n),
        Lang::En => format!("{} {}", t(lang, "read"), n),
    }
}

/// 主题模式文案。
pub fn theme_label(lang: Lang, mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => t(lang, "themeSystem"),
        ThemeMode::Light => t(lang, "themeLight"),
        ThemeMode::Dark => t(lang, "themeDark"),
    }
}

/// 「已导出 N 份清单」/「Exported N manifest(s)」。
pub fn exported_manifests(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Zh => format!("{} {} 份清单", t(lang, "exported"), n),
        Lang::En => {
            if n == 1 {
                format!("{} 1 manifest", t(lang, "exported"))
            } else {
                format!("{} {} manifests", t(lang, "exported"), n)
            }
        }
    }
}

/// 「已删除 N 项」/「Deleted N items」。
pub fn deleted_items(lang: Lang, n: usize) -> String {
    format!("{} {} {}", t(lang, "deleted"), n, t(lang, "items"))
}

/// 「已清空 [N 项]」/「Cleared [N items]」。
pub fn cleared_items(lang: Lang, n: usize) -> String {
    if n == 0 {
        t(lang, "cleared").to_string()
    } else {
        format!("{} {} {}", t(lang, "cleared"), n, t(lang, "items"))
    }
}

/// 页面标题文案 key（导航/状态栏使用，与页面枚举对应）。
pub fn page_key(page: usize) -> &'static str {
    match page {
        0 => "calc",
        1 => "verify",
        2 => "history",
        _ => "about",
    }
}

/// 导出对话框默认文件名对应的算法扩展名。
pub fn algo_ext(algo: Algo) -> &'static str {
    match algo {
        Algo::Md5 => "md5",
        Algo::Sha1 => "sha1",
        Algo::Sha256 => "sha256",
        Algo::Sha512 => "sha512",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_exist_for_both_languages() {
        let keys = [
            "calc", "verify", "history", "about", "exportList", "exportByFile", "exportBatch",
            "exportTitle", "exportDir", "cancel", "detailTitle", "rMissing", "themeSystem",
            "rememberCalcAlgos", "on", "off", "badManifestExt",
        ];
        for k in keys {
            assert!(zh(k).is_some(), "zh missing {k}");
            assert!(en(k).is_some(), "en missing {k}");
        }
        assert_eq!(t(Lang::Zh, "calc"), "计算");
        assert_eq!(t(Lang::En, "calc"), "Calc");
        assert_eq!(t(Lang::En, "不存在的key"), "不存在的key");
    }

    #[test]
    fn reasons_and_dynamic_text() {
        assert_eq!(tr_reason(Lang::Zh, "路径越界"), "路径越界");
        assert_eq!(tr_reason(Lang::En, "路径越界"), "path traversal");
        assert_eq!(tr_reason(Lang::En, "custom"), "custom");
        assert_eq!(fmt_threads(Lang::Zh, 4), "4 线程");
        assert_eq!(fmt_threads(Lang::En, 1), "1 thread");
        assert_eq!(fmt_threads(Lang::En, 4), "4 threads");
        assert_eq!(exp_placeholder(Lang::Zh, 64), "64 位十六进制");
        assert_eq!(exp_placeholder(Lang::En, 64), "64 hex chars");
        assert_eq!(exported_manifests(Lang::En, 1), "Exported 1 manifest");
        assert_eq!(exported_manifests(Lang::En, 3), "Exported 3 manifests");
        assert_eq!(exported_manifests(Lang::Zh, 3), "已导出 3 份清单");
        assert_eq!(theme_label(Lang::En, ThemeMode::System), "System");
    }
}
