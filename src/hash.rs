//! 流式分块哈希引擎。
//!
//! - 内存占用恒定为一个分块（默认 512 KiB），不随文件大小增长。
//! - 一次分块读取同时喂给本次选中的所有算法，并分别累计各算法耗时。
//! - 逐块校验文件长度与修改时间，计算期间文件变动立即中断。
//! - 空文件、超大文件、路径异常均由调用方与 [`HashError`] 统一处理。

use digest::Digest;
use md5::Md5;
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Instant, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Algo {
    #[serde(rename = "MD5")]
    Md5,
    #[serde(rename = "SHA-1")]
    Sha1,
    #[serde(rename = "SHA-256")]
    Sha256,
    #[serde(rename = "SHA-512")]
    Sha512,
}

impl Algo {
    pub const ALL: [Algo; 4] = [Algo::Md5, Algo::Sha1, Algo::Sha256, Algo::Sha512];

    pub fn name(self) -> &'static str {
        match self {
            Algo::Md5 => "MD5",
            Algo::Sha1 => "SHA-1",
            Algo::Sha256 => "SHA-256",
            Algo::Sha512 => "SHA-512",
        }
    }

    pub fn hex_len(self) -> usize {
        match self {
            Algo::Md5 => 32,
            Algo::Sha1 => 40,
            Algo::Sha256 => 64,
            Algo::Sha512 => 128,
        }
    }

    /// GNU coreutils 惯例的清单文件名。
    pub fn manifest_name(self) -> &'static str {
        match self {
            Algo::Md5 => "MD5SUMS.md5",
            Algo::Sha1 => "SHA1SUMS.sha1",
            Algo::Sha256 => "SHA256SUMS.sha256",
            Algo::Sha512 => "SHA512SUMS.sha512",
        }
    }

    pub fn from_hex_len(n: usize) -> Option<Algo> {
        Self::ALL.into_iter().find(|a| a.hex_len() == n)
    }

    pub fn from_manifest_name(name: &str) -> Option<Algo> {
        let low = name.to_ascii_lowercase();
        if low.ends_with(".md5") {
            Some(Algo::Md5)
        } else if low.ends_with(".sha1") {
            Some(Algo::Sha1)
        } else if low.ends_with(".sha256") {
            Some(Algo::Sha256)
        } else if low.ends_with(".sha512") {
            Some(Algo::Sha512)
        } else {
            Self::from_hex_len(0)
        }
    }

    pub fn parse(s: &str) -> Option<Algo> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(s))
    }
}

fn to_hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        use fmt::Write as _;
        let _ = write!(s, "{:02x}", x);
    }
    s
}

enum Engine {
    Md5(Md5),
    Sha1(Sha1),
    Sha256(Sha256),
    Sha512(Sha512),
}

impl Engine {
    fn new(a: Algo) -> Self {
        match a {
            Algo::Md5 => Engine::Md5(Md5::new()),
            Algo::Sha1 => Engine::Sha1(Sha1::new()),
            Algo::Sha256 => Engine::Sha256(Sha256::new()),
            Algo::Sha512 => Engine::Sha512(Sha512::new()),
        }
    }
    fn update(&mut self, data: &[u8]) {
        match self {
            Engine::Md5(h) => h.update(data),
            Engine::Sha1(h) => h.update(data),
            Engine::Sha256(h) => h.update(data),
            Engine::Sha512(h) => h.update(data),
        }
    }
    fn finish_hex(self) -> String {
        match self {
            Engine::Md5(h) => to_hex(&h.finalize()),
            Engine::Sha1(h) => to_hex(&h.finalize()),
            Engine::Sha256(h) => to_hex(&h.finalize()),
            Engine::Sha512(h) => to_hex(&h.finalize()),
        }
    }
}

/// 一次操作的多算法增量引擎。分块数据只遍历一次，各算法分别计时。
pub struct MultiHash {
    engines: Vec<(Algo, Engine)>,
    times_ms: BTreeMap<Algo, f64>,
}

impl MultiHash {
    pub fn new(algos: &[Algo]) -> Self {
        let mut seen = BTreeMap::new();
        for a in algos {
            seen.entry(*a).or_insert_with(|| Engine::new(*a));
        }
        MultiHash {
            engines: seen.into_iter().collect(),
            times_ms: BTreeMap::new(),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        for (a, e) in &mut self.engines {
            let t = Instant::now();
            e.update(data);
            *self.times_ms.entry(*a).or_insert(0.0) += t.elapsed().as_secs_f64() * 1000.0;
        }
    }

    /// 返回（摘要表, 各算法累计耗时 ms）。
    pub fn finish(self) -> (BTreeMap<Algo, String>, BTreeMap<Algo, f64>) {
        let mut hashes = BTreeMap::new();
        for (a, e) in self.engines {
            hashes.insert(a, e.finish_hex());
        }
        (hashes, self.times_ms)
    }
}

/// 内存数据的便捷接口，也用于自检与单元测试。
pub fn hash_bytes(data: &[u8], algos: &[Algo]) -> BTreeMap<Algo, String> {
    let mut mh = MultiHash::new(algos);
    mh.update(data);
    mh.finish().0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChunkInfo {
    pub index: u64,
    pub offset: u64,
    pub size: usize,
    pub micros: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HashOutcome {
    pub hashes: BTreeMap<Algo, String>,
    pub times_ms: BTreeMap<Algo, f64>,
    pub chunks: Vec<ChunkInfo>,
    pub bytes: u64,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Progress {
    pub read: u64,
    pub total: u64,
    pub chunks: usize,
    pub name: String,
}

#[derive(Debug)]
pub enum HashError {
    Io(io::Error),
    Changed(String),
    Canceled,
}

impl fmt::Display for HashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HashError::Io(e) => write!(f, "{}", e),
            HashError::Changed(s) => write!(f, "{}", s),
            HashError::Canceled => write!(f, "已取消"),
        }
    }
}

impl From<io::Error> for HashError {
    fn from(e: io::Error) -> Self {
        HashError::Io(e)
    }
}

/// 流式分块计算单个文件。
///
/// - `chunk_size`：分块字节数，由设置控制（256 KiB – 4 MiB）。
/// - `on_progress`：每块回调，调用方负责把进度转交给 UI 线程。
/// - `cancel`：每块检查，返回 true 时立即中止。
pub fn hash_file(
    path: &Path,
    name: &str,
    algos: &[Algo],
    chunk_size: usize,
    on_progress: &(dyn Fn(Progress) + Sync),
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<HashOutcome, HashError> {
    // 由调用方（设置）决定分块大小；引擎忠实执行，便于覆盖补位边界与测试。
    let chunk_size = chunk_size.max(1).min(16 * 1024 * 1024);
    let meta0 = fs::metadata(path)?;
    let size0 = meta0.len();
    let modified0: Option<SystemTime> = meta0.modified().ok();

    let file = fs::File::open(path)?;
    let mut reader = io::BufReader::with_capacity(chunk_size, file);
    let mut mh = MultiHash::new(algos);
    let mut buf = vec![0u8; chunk_size];
    let mut chunks = Vec::new();
    let mut offset: u64 = 0;
    let mut index: u64 = 0;
    let started = Instant::now();

    loop {
        if cancel() {
            return Err(HashError::Canceled);
        }
        // 尽量读满一个分块；本地常规文件通常一次读满，管道/稀疏文件则循环填充。
        let mut filled = 0usize;
        while filled < chunk_size {
            let n = reader.read(&mut buf[filled..])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            break;
        }

        let t = Instant::now();
        mh.update(&buf[..filled]);
        let micros = t.elapsed().as_micros().min(u64::MAX as u128) as u64;
        chunks.push(ChunkInfo {
            index: index + 1,
            offset,
            size: filled,
            micros,
        });
        offset += filled as u64;
        index += 1;

        // 文件在计算期间被改动：长度或修改时间任一变化即中断，避免产出不可信摘要。
        if let Ok(m) = fs::metadata(path) {
            if m.len() != size0 || m.modified().ok() != modified0 {
                return Err(HashError::Changed("文件在计算期间发生变化".into()));
            }
        }

        on_progress(Progress {
            read: offset,
            total: size0,
            chunks: chunks.len(),
            name: name.to_string(),
        });
    }

    let (hashes, times_ms) = mh.finish();
    Ok(HashOutcome {
        hashes,
        times_ms,
        chunks,
        bytes: offset,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

/// 标准测试向量（空串与 "abc"）。启动时自检，结果在「关于」页展示。
pub const VECTORS: &[(Algo, &str, &str)] = &[
    (Algo::Md5, "", "d41d8cd98f00b204e9800998ecf8427e"),
    (Algo::Md5, "abc", "900150983cd24fb0d6963f7d28e17f72"),
    (Algo::Sha1, "", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
    (Algo::Sha1, "abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
    (
        Algo::Sha256,
        "",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        Algo::Sha256,
        "abc",
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ),
    (
        Algo::Sha512,
        "",
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
    ),
    (
        Algo::Sha512,
        "abc",
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
    ),
];

#[derive(Clone, Debug)]
pub struct SelfTestResult {
    pub algo: Algo,
    pub input: &'static str,
    pub expect: &'static str,
    pub got: String,
    pub pass: bool,
}

pub fn self_test() -> Vec<SelfTestResult> {
    VECTORS
        .iter()
        .map(|(algo, input, expect)| {
            let got = hash_bytes(input.as_bytes(), &[*algo])
                .get(algo)
                .cloned()
                .unwrap_or_default();
            let pass = got == *expect;
            SelfTestResult {
                algo: *algo,
                input,
                expect,
                got,
                pass,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn tmp(name: &str, data: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("integrity-test-{}-{}", name, std::process::id()));
        fs::write(&p, data).unwrap();
        p
    }

    #[test]
    fn standard_vectors() {
        for r in self_test() {
            assert!(r.pass, "{} {:?}: {} != {}", r.algo.name(), r.input, r.got, r.expect);
        }
    }

    /// 与一次性摘要逐字节比对，覆盖各算法补位边界与分块边界。
    #[test]
    fn streaming_matches_oneshot_across_chunk_boundaries() {
        let lens = [0usize, 1, 55, 56, 63, 64, 65, 127, 128, 129, 255, 256, 1000, 4097];
        let chunks = [1usize, 7, 32, 55, 56, 64, 128, 512, 4096];
        for len in lens {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let expect = hash_bytes(&data, &Algo::ALL);
            for cs in chunks {
                let p = tmp("boundary", &data);
                let out = hash_file(&p, "boundary.bin", &Algo::ALL, cs, &|_| {}, &|| false).unwrap();
                let _ = fs::remove_file(&p);
                assert_eq!(out.bytes, len as u64, "bytes len={} chunk={}", len, cs);
                assert_eq!(out.hashes, expect, "len={} chunk={}", len, cs);
                let expected_chunks = if len == 0 { 0 } else { len.div_ceil(cs) };
                assert_eq!(out.chunks.len(), expected_chunks, "chunks len={} chunk={}", len, cs);
            }
        }
    }

    #[test]
    fn empty_file_produces_vector_and_no_chunks() {
        let p = tmp("empty", &[]);
        let out = hash_file(&p, "empty.bin", &Algo::ALL, 512 * 1024, &|_| {}, &|| false).unwrap();
        let _ = fs::remove_file(&p);
        assert!(out.chunks.is_empty());
        assert_eq!(out.bytes, 0);
        for r in self_test() {
            if r.input.is_empty() {
                assert_eq!(out.hashes.get(&r.algo).unwrap(), r.expect);
            }
        }
    }

    #[test]
    fn cancellation_stops_immediately() {
        let p = tmp("cancel", &[7u8; 4096]);
        let err = hash_file(&p, "cancel.bin", &Algo::ALL, 64, &|_| {}, &|| true).unwrap_err();
        let _ = fs::remove_file(&p);
        assert!(matches!(err, HashError::Canceled));
    }

    #[test]
    fn abort_when_file_changes_during_read() {
        let p = tmp("changed", &[3u8; 256]);
        let p2 = p.clone();
        let once = AtomicBool::new(false);
        let on_progress = move |_p: Progress| {
            if !once.swap(true, Ordering::SeqCst) {
                fs::write(&p2, vec![9u8; 512]).unwrap();
            }
        };
        let err = hash_file(&p, "changed.bin", &Algo::ALL, 32, &on_progress, &|| false).unwrap_err();
        let _ = fs::remove_file(&p);
        assert!(matches!(err, HashError::Changed(_)), "got {:?}", err);
    }

    #[test]
    fn missing_path_is_an_error() {
        let p = std::env::temp_dir().join("integrity-definitely-missing-file.bin");
        let _ = fs::remove_file(&p);
        let err = hash_file(&p, "missing", &Algo::ALL, 4096, &|_| {}, &|| false).unwrap_err();
        assert!(matches!(err, HashError::Io(_)));
    }

    #[test]
    fn algo_names_and_hex_lengths() {
        assert_eq!(Algo::from_hex_len(64), Some(Algo::Sha256));
        assert_eq!(Algo::from_hex_len(128), Some(Algo::Sha512));
        assert_eq!(Algo::from_hex_len(48), None);
        assert_eq!(Algo::Sha256.manifest_name(), "SHA256SUMS.sha256");
        assert_eq!(Algo::parse("sha-1"), Some(Algo::Sha1));
    }
}
