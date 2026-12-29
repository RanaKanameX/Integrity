#!/usr/bin/env bash
# Linux 交叉编译 Windows x64 release 版本。
# 依赖：rustup（x86_64-pc-windows-msvc 目标）、cargo-xwin、clang/lld。
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add x86_64-pc-windows-msvc
# 重映射编译路径：panic 位置信息不再携带构建机的绝对路径。
# 多条规则按顺序匹配、后者优先，因此更具体的镜像目录规则要放在最后。
# registry 镜像目录名（rsproxy.cn-<hash>）因机器而异，未匹配时回落到 /dep 前缀。
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
REG_SRC="$CARGO_HOME_DIR/registry/src"
MIRROR="$(ls "$REG_SRC" 2>/dev/null | head -1)"
export RUSTFLAGS="--remap-path-prefix=$CARGO_HOME_DIR/registry=/dep --remap-path-prefix=$REG_SRC/$MIRROR=/dep/src --remap-path-prefix=$PWD=/integrity"
# GPUI 的 D3D11 着色器需由 Windows 上的 fxc.exe 预编译为 .cso；
# 交叉构建时用 GPUI_SHADERS_DIR 指向包含 16 个 .cso 的目录
# （取自 Windows 上同版本 gpui_renderer_d3d11 的 OUT_DIR）。
if [[ -z "${GPUI_SHADERS_DIR:-}" ]]; then
  echo "请设置 GPUI_SHADERS_DIR 为预编译着色器目录（含 quad_vs.cso 等 16 个文件）" >&2
  exit 1
fi
cargo xwin build --release --target x86_64-pc-windows-msvc

EXE=target/x86_64-pc-windows-msvc/release/Integrity.exe
echo "产物：$EXE"
