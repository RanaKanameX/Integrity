#!/usr/bin/env bash
# Linux 交叉编译 Windows x64 release 版本。
# 依赖：rustup（x86_64-pc-windows-msvc 目标）、cargo-xwin、clang/lld。
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add x86_64-pc-windows-msvc
# 重映射编译路径：panic 位置信息不再携带构建机的绝对路径。
# 多条规则按顺序匹配、后者优先，因此更具体的镜像目录规则要放在最后。
# registry 镜像目录名（rsproxy.cn-<hash>）因机器而异，未匹配时回落到 /dep 前缀。
REG_SRC="$HOME/.cargo/registry/src"
MIRROR="$(ls "$REG_SRC" 2>/dev/null | head -1)"
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry=/dep --remap-path-prefix=$REG_SRC/$MIRROR=/dep/src --remap-path-prefix=$PWD=/integrity"
cargo xwin build --release --target x86_64-pc-windows-msvc

EXE=target/x86_64-pc-windows-msvc/release/Integrity.exe
echo "产物：$EXE"
