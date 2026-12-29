//! 构建脚本：Windows 目标下把 `assets/windows/resources.res`（图标 + 清单 +
//! 版本信息，由 llvm-rc 从 `assets/windows/app.rc` 编译）链入可执行文件的资源节。

fn main() {
    if let Ok(target) = std::env::var("TARGET") {
        println!("cargo:rustc-env=INTEGRITY_TARGET={target}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={}/assets/windows/resources.res", manifest_dir);
        println!("cargo:rerun-if-changed=assets/windows/resources.res");
    }
}
