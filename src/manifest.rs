//! 标准校验清单（`.sha256` / `.sha1` / `.md5`）解析与导出。
//!
//! 兼容 GNU coreutils `md5sum / sha1sum / sha256sum / sha512sum -c`：
//! - 普通行：`<小写 hex>␠␠<文件名>`（或 `␠*` 表示二进制读取）。
//! - 转义行：文件名含反斜杠或换行时，整行前置 `\\`，并对文件名做
//!   `\\` → `\\\\`、`\n` → `\\n`、`\r` → `\\r` 转义。
//!
//! 解析阶段同时完成异常输入拦截：路径遍历、绝对路径、控制字符、格式错误、
//! 非法 UTF-8。被拦截的行保留为带原因的错误条目，供界面展示「错误」状态。

use crate::hash::Algo;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Checks {
    pub traversal: usize,
    pub absolute: usize,
    pub control: usize,
    pub format: usize,
    pub encoding: usize,
    pub passed: usize,
}

impl Checks {
    pub fn blocked(&self) -> usize {
        self.traversal + self.absolute + self.control + self.format + self.encoding
    }

    /// 累加另一份清单的检查计数（批量校验多份清单时合并展示）。
    pub fn merge(&mut self, o: &Checks) {
        self.traversal += o.traversal;
        self.absolute += o.absolute;
        self.control += o.control;
        self.format += o.format;
        self.encoding += o.encoding;
        self.passed += o.passed;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub hash: String,
    pub algo: Algo,
    pub name: String,
    pub binary: bool,
    pub escaped: bool,
    /// Some(原因) 表示该行被安全策略拦截，校验时记为「错误」。
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParseResult {
    pub entries: Vec<Entry>,
    pub blocked_lines: Vec<String>,
    pub checks: Checks,
}

pub fn escape_name(n: &str) -> String {
    let mut s = String::with_capacity(n.len() + 4);
    for c in n.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            _ => s.push(c),
        }
    }
    s
}

pub fn unescape_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(x) => out.push(x),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn needs_escape(n: &str) -> bool {
    n.contains('\\') || n.contains('\n') || n.contains('\r')
}

/// 导出单算法标准清单。一次操作算了多个算法时，调用方按算法分别导出，
/// 绝不把不同长度的摘要混进同一个清单文件。
pub fn export_manifest(algo: Algo, items: &[(String, String)]) -> String {
    let mut out = String::new();
    for (hash, name) in items {
        if hash.len() != algo.hex_len() || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let hash = hash.to_ascii_lowercase();
        if needs_escape(name) {
            out.push('\\');
            out.push_str(&hash);
            out.push_str("  ");
            out.push_str(&escape_name(name));
            out.push('\n');
        } else {
            out.push_str(&hash);
            out.push_str("  ");
            out.push_str(name);
            out.push('\n');
        }
    }
    out
}

fn is_bad_control(c: char) -> bool {
    c.is_control() && c != '\t'
}

/// 校验清单中的文件名。返回 Ok 或拦截原因。
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("空文件名");
    }
    // 解析后由 GNU 转义还原出的换行/回车是合法文件名字符，其余控制字符一律拦截。
    for c in name.chars() {
        if c.is_control() && !matches!(c, '\n' | '\r') {
            return Err("控制字符");
        }
    }
    let bytes = name.as_bytes();
    if bytes[0] == b'/' || bytes[0] == b'\\' {
        return Err("绝对路径");
    }
    // Windows 盘符（C:\... 或 C:foo）与 UNC 路径
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err("绝对路径");
    }
    // 路径遍历：正斜杠与反斜杠都视作分隔符
    for part in name.split(|c| c == '/' || c == '\\') {
        if part == ".." {
            return Err("路径越界");
        }
    }
    Ok(())
}

fn bump(checks: &mut Checks, reason: &str) {
    match reason {
        "路径越界" => checks.traversal += 1,
        "绝对路径" => checks.absolute += 1,
        "控制字符" => checks.control += 1,
        "非法编码" => checks.encoding += 1,
        _ => checks.format += 1,
    }
}

pub fn parse_manifest(text: &str) -> ParseResult {
    parse_manifest_impl(text, 0)
}

pub fn parse_manifest_bytes(bytes: &[u8]) -> ParseResult {
    let mut encoding = 0usize;
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            encoding = 1;
            String::from_utf8_lossy(bytes).into_owned()
        }
    };
    let mut r = parse_manifest_impl(&text, encoding);
    r.checks.encoding = encoding;
    r
}

fn parse_manifest_impl(text: &str, encoding: usize) -> ParseResult {
    let mut entries = Vec::new();
    let mut blocked_lines = Vec::new();
    let mut checks = Checks {
        encoding,
        ..Default::default()
    };

    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim().is_empty() {
            continue;
        }
        if line.chars().any(is_bad_control) {
            checks.control += 1;
            blocked_lines.push(line.to_string());
            continue;
        }

        let escaped = line.starts_with('\\');
        let body = if escaped { &line[1..] } else { line };
        let Some(sp) = body.find(' ') else {
            checks.format += 1;
            blocked_lines.push(line.to_string());
            continue;
        };
        let hash_raw = &body[..sp];
        let rest = &body[sp..];
        let (name_raw, binary) = if let Some(n) = rest.strip_prefix("  ") {
            (n, false)
        } else if let Some(n) = rest.strip_prefix(" *") {
            (n, true)
        } else {
            checks.format += 1;
            blocked_lines.push(line.to_string());
            continue;
        };
        if name_raw.is_empty()
            || hash_raw.len() % 2 != 0
            || !hash_raw.bytes().all(|b| b.is_ascii_hexdigit())
        {
            checks.format += 1;
            blocked_lines.push(line.to_string());
            continue;
        }
        let Some(algo) = Algo::from_hex_len(hash_raw.len()) else {
            checks.format += 1;
            blocked_lines.push(line.to_string());
            continue;
        };

        let name = if escaped {
            unescape_name(name_raw)
        } else {
            name_raw.to_string()
        };
        let reason = validate_name(&name).err().map(|s| s.to_string());
        match &reason {
            Some(r) => {
                bump(&mut checks, r);
                blocked_lines.push(line.to_string());
            }
            None => checks.passed += 1,
        }
        entries.push(Entry {
            hash: hash_raw.to_ascii_lowercase(),
            algo,
            name,
            binary,
            escaped,
            reason,
        });
    }

    ParseResult {
        entries,
        blocked_lines,
        checks,
    }
}

/// 允许作为清单载入的文件扩展名（与旧版选择器过滤保持一致）。
pub const MANIFEST_EXTENSIONS: [&str; 6] = ["md5", "sha1", "sha256", "sha512", "txt", "sums"];

/// 载入前先按扩展名拦截，避免误选大文件时整体读入导致界面卡顿。
pub fn has_manifest_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            MANIFEST_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

/// 由清单文件名推断算法；无法推断时回退到第一条摘要的长度。
pub fn detect_algo(filename: &str, first_hash_len: Option<usize>) -> Option<Algo> {
    let low = filename.to_ascii_lowercase();
    let by_ext = if low.ends_with(".md5") {
        Some(Algo::Md5)
    } else if low.ends_with(".sha1") {
        Some(Algo::Sha1)
    } else if low.ends_with(".sha256") {
        Some(Algo::Sha256)
    } else if low.ends_with(".sha512") {
        Some(Algo::Sha512)
    } else {
        None
    };
    by_ext.or_else(|| first_hash_len.and_then(Algo::from_hex_len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::hash_bytes;

    #[test]
    fn exported_manifest_roundtrips() {
        let names = [
            "plain.bin".to_string(),
            "back\\slash.bin".to_string(),
            "line\nbreak.bin".to_string(),
        ];
        let items: Vec<(String, String)> = names
            .iter()
            .map(|n| (hash_bytes(n.as_bytes(), &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone(), n.clone()))
            .collect();
        let text = export_manifest(Algo::Sha256, &items);
        // 转义行必须是「整行前置反斜杠」的 GNU 格式
        assert!(text.contains("\\"), "转义行应前置反斜杠");
        let r = parse_manifest(&text);
        assert_eq!(r.entries.len(), 3);
        assert_eq!(r.checks.blocked(), 0);
        for (i, e) in r.entries.iter().enumerate() {
            assert_eq!(e.reason, None);
            assert_eq!(e.algo, Algo::Sha256);
            assert_eq!(e.name, names[i]);
        }
    }

    #[test]
    fn gnu_native_output_is_accepted() {
        let h = hash_bytes(b"data", &[Algo::Sha256]).get(&Algo::Sha256).unwrap().clone();
        let text = format!("{}  file.bin\n{} *binary.bin\n", h, h);
        let r = parse_manifest(&text);
        assert_eq!(r.entries.len(), 2);
        assert!(r.entries[1].binary);
        assert_eq!(r.checks.blocked(), 0);
    }

    #[test]
    fn traversal_and_absolute_paths_are_blocked() {
        let h32 = "a".repeat(32);
        let h64 = "b".repeat(64);
        let text = format!(
            "{}  ../config/secrets.env\n{}  C:\\Windows\\system32\\x.dll\n{}  /etc/passwd\n{}  ok.bin\n",
            h64, h64, h64, h32
        );
        let r = parse_manifest(&text);
        assert_eq!(r.entries.len(), 4);
        assert_eq!(r.checks.traversal, 1);
        assert_eq!(r.checks.absolute, 2);
        assert_eq!(r.checks.passed, 1);
        assert_eq!(r.entries[0].reason.as_deref(), Some("路径越界"));
        assert_eq!(r.entries[1].reason.as_deref(), Some("绝对路径"));
    }

    #[test]
    fn malformed_lines_and_control_chars_are_counted() {
        let h = "c".repeat(64);
        let mut text = format!("{}  ok.bin\nnot-a-hash  bad.bin\n{}  broken\n", h, "z".repeat(63));
        text.push_str(&format!("{}  bad\u{0001}name.bin\n", h));
        let r = parse_manifest(&text);
        assert_eq!(r.entries.len(), 1);
        assert!(r.checks.format >= 2);
        assert_eq!(r.checks.control, 1);
        assert_eq!(r.checks.passed, 1);
    }

    #[test]
    fn invalid_utf8_is_detected() {
        let mut bytes = b"aa  ok.bin\n".to_vec();
        bytes.extend_from_slice(&[0xff, 0xfe, b'\n']);
        let r = parse_manifest_bytes(&bytes);
        assert_eq!(r.checks.encoding, 1);
    }

    #[test]
    fn mixed_algorithm_export_is_rejected() {
        // 导出时只保留与目标算法等长的摘要
        let items = vec![
            ("a".repeat(32), "a.bin".to_string()),
            ("b".repeat(64), "b.bin".to_string()),
        ];
        let text = export_manifest(Algo::Sha256, &items);
        assert!(!text.contains(&"a".repeat(32)));
        assert!(text.contains(&"b".repeat(64)));
    }

    /// 与真实 GNU coreutils 对拍：导出的清单必须能被 `sha256sum -c` 全部判定 OK。
    #[cfg(unix)]
    #[test]
    fn gnu_coreutils_accepts_exported_manifest() {
        use std::fs;
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!("integrity-gnu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let names = ["plain.bin", "back\\slash.bin", "line\nbreak.bin"];
        let mut items = Vec::new();
        for n in names {
            let data = n.as_bytes();
            fs::write(dir.join(n), data).unwrap();
            let h = hash_bytes(data, &[Algo::Sha256])
                .get(&Algo::Sha256)
                .unwrap()
                .clone();
            items.push((h, n.to_string()));
        }
        fs::write(dir.join("SHA256SUMS.sha256"), export_manifest(Algo::Sha256, &items)).unwrap();
        let out = Command::new("sha256sum")
            .arg("-c")
            .arg("SHA256SUMS.sha256")
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detect_algo_from_name_or_hash_length() {
        assert_eq!(detect_algo("SHA256SUMS.sha256", None), Some(Algo::Sha256));
        assert_eq!(detect_algo("list.txt", Some(32)), Some(Algo::Md5));
        assert_eq!(detect_algo("list.txt", None), None);
    }

    #[test]
    fn manifest_extension_guard() {
        for name in [
            "a.md5",
            "a.sha1",
            "a.sha256",
            "sums.SHA512",
            "list.txt",
            "SHA256SUMS.sums",
        ] {
            assert!(has_manifest_extension(Path::new(name)), "{name}");
        }
        for name in ["a.bin", "a.exe", "a.iso", "a.sha256.bak", "README", ".sha256"] {
            assert!(!has_manifest_extension(Path::new(name)), "{name}");
        }
    }
}
