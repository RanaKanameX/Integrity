//! 构建脚本：Windows 目标下用资源编译器把 `assets/windows/app.rc`
//! （图标 + 清单 + 版本信息）编译为 `OUT_DIR/resources.res` 并链入可执行文件。
//! 生成物不入库。资源编译器按以下顺序查找：`RC` 环境变量、`llvm-rc`、
//! `rc.exe`（PATH），以及 Windows SDK 的 `bin/<版本>/<架构>/rc.exe`。

use std::path::PathBuf;
use std::process::Command;

fn main() {
    if let Ok(target) = std::env::var("TARGET") {
        println!("cargo:rustc-env=INTEGRITY_TARGET={target}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    for file in ["app.rc", "app.ico", "app.manifest"] {
        println!("cargo:rerun-if-changed=assets/windows/{file}");
    }
    println!("cargo:rerun-if-env-changed=RC");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc_dir = manifest_dir.join("assets").join("windows");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let out_res = out_dir.join("resources.res");

    let mut errors = Vec::new();
    let mut built = false;
    for compiler in rc_candidates() {
        let status = Command::new(&compiler)
            .current_dir(&rc_dir)
            .arg("/nologo")
            .arg("/fo")
            .arg(&out_res)
            .arg("app.rc")
            .status();
        match status {
            Ok(s) if s.success() => {
                built = true;
                break;
            }
            Ok(s) => errors.push(format!("{} 退出码 {:?}", compiler.display(), s.code())),
            Err(e) => errors.push(format!("{}: {e}", compiler.display())),
        }
    }
    if !built {
        panic!(
            "无法编译 assets/windows/app.rc（需要 Windows SDK 的 rc.exe 或 llvm-rc，\
             也可通过 RC 环境变量指定）：{}",
            errors.join("; ")
        );
    }

    println!("cargo:rustc-link-arg-bins={}", out_res.display());
}

fn rc_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(rc) = std::env::var("RC") {
        if !rc.trim().is_empty() {
            candidates.push(PathBuf::from(rc));
        }
    }
    candidates.push(PathBuf::from("llvm-rc"));
    candidates.push(PathBuf::from("rc.exe"));

    let arch = match std::env::var("TARGET").unwrap_or_default().split('-').next() {
        Some("x86_64") => "x64",
        Some("aarch64") => "arm64",
        Some("i686") | Some("i586") | Some("x86") => "x86",
        _ => "x64",
    };

    let mut sdk_bins = Vec::new();
    if let Ok(bin) = std::env::var("WindowsSdkBinPath") {
        sdk_bins.push(PathBuf::from(bin));
    }
    if let Ok(dir) = std::env::var("WindowsSdkDir") {
        let bin = PathBuf::from(dir).join("bin");
        if let Ok(version) = std::env::var("WindowsSDKVersion") {
            sdk_bins.push(bin.join(version.trim_end_matches('\\')));
        }
        sdk_bins.push(bin);
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = std::env::var(var) {
            sdk_bins.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
        }
    }

    for bin in sdk_bins {
        let rc = bin.join(arch).join("rc.exe");
        if rc.is_file() {
            candidates.push(rc);
        }
        // 版本目录（如 10.0.22621.0）：取最高版本优先。
        if let Ok(entries) = std::fs::read_dir(&bin) {
            let mut versions: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.join(arch).join("rc.exe").is_file())
                .collect();
            versions.sort();
            versions.reverse();
            for version in versions {
                candidates.push(version.join(arch).join("rc.exe"));
            }
        }
    }
    candidates
}
