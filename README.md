<p align="center">
  <img src="assets/app.svg" width="112" height="112" alt="Integrity">
</p>

<h1 align="center">Integrity</h1>

<p align="center">Windows 本地文件哈希计算与校验工具</p>

<p align="center">
  <img alt="version" src="https://img.shields.io/badge/version-2.1.3-0078D4?style=flat-square">&nbsp;
  <img alt="platform" src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078D4?style=flat-square&logo=windows11&logoColor=white">&nbsp;
  <img alt="rust" src="https://img.shields.io/badge/rust-1.77%2B-000000?style=flat-square&logo=rust&logoColor=white">&nbsp;
  <img alt="gpui" src="https://img.shields.io/badge/gpui-0.3-3D7A52?style=flat-square">&nbsp;
  <img alt="license" src="https://img.shields.io/badge/license-MIT-3D7A52?style=flat-square">
</p>

<p align="center"><sub>一次读取，同时计算 MD5 · SHA-1 · SHA-256 · SHA-512，流式分块处理，超大文件与空文件一样从容。</sub></p>

---

## 特性

- **流式分块计算**：内存占用恒定为一个分块，GB 级文件不爆内存；一次读取同时喂给全部所选算法。
- **批量任务**：一次选择/拖入多个文件，结果按"一个文件一次操作"记录，点击上方文件列表即可在结果间切换。
- **结果导出**：单文件按默认名 `<原文件名去扩展名>.<算法扩展名>` 导出（如 `001.jpg` → `001.sha256`）；批量结果可按文件单独导出或整批完整导出，格式兼容 GNU coreutils 清单。
- **手动校验**：支持清单文件（兼容 `md5sum / sha1sum / sha256sum / sha512sum -c`，含特殊文件名转义）与手动粘贴预期值两种方式。
- **三态结论**：匹配 / 失败 / 错误，空文件、特殊路径、文件在计算中发生变动等异常统一归类，绝不静默误报。
- **随时取消**：任意阶段可中断，已完成的文件结果正常保留。
- **GNU 清单互通**：导出的清单可直接被 GNU coreutils 的 `sha256sum -c` 等工具识别，反之亦然。
- **双语界面**：中文 / English 即时切换；主题支持 跟随系统 / 浅色 / 深色。
- **原生界面**：基于 GPUI 0.3 的纯 Rust 自绘界面（无 WebView、无前端脚本），启动快、体积小。
- **便携数据**：设置与历史保存在软件所在目录的 `data\` 子目录（`settings.json`、`history.json`），首次写入自动创建，不写注册表。

## 运行要求

- Windows 10 1803+ / Windows 11，需要支持 Direct3D 11 的显卡驱动（系统自带），**无需 WebView2**。
- 仅使用系统 DLL，**不联网、不写注册表**（仅读取系统深浅色主题偏好）。

## 架构

```
src/                  ← 平台无关核心库 integrity（可跨平台单元测试）
├── hash.rs           流式分块哈希、多算法一次遍历、取消与变动检测
├── manifest.rs       GNU coreutils 兼容清单解析/导出、路径安全拦截
├── model.rs          设置 / 历史 / 任务结果数据模型
├── ops.rs            计算/校验/导出任务编排与清单命名
├── i18n.rs           中英文文案
└── util.rs           十六进制分组、大小格式化等

src/                  ← GPUI 桌面应用（与核心库同目录，bin 目标）
├── main.rs           入口、平台初始化、窗口与快捷键
├── app.rs            应用状态、异步任务、历史与设置持久化
├── view.rs           自绘界面（标题栏、四页布局、弹窗、拖放遮罩）
├── input.rs          自绘十六进制输入框（选区、复制粘贴、横向滚动）
├── theme.rs          浅色 / 深色配色
└── icons.rs          内嵌 SVG 图标

assets/               ← 应用图标、徽章与 Windows 资源（图标 / 清单 / 版本信息）
```

最终产物为单个 `Integrity.exe`，资源全部内嵌（图标、界面图标 SVG、着色器字节码）。

## 构建

### Windows（MSVC）

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release
```

需要 Windows SDK 的 `rc.exe`（`build.rs` 将 `assets/windows/app.rc` 编译为资源并链入可执行文件）与 `fxc.exe`（编译 GPUI D3D11 着色器，自动从 Windows SDK 查找）。

### Linux 交叉编译

```bash
scripts/build-cross.sh
```

脚本使用 `cargo-xwin`（自动拉取 Windows SDK/CRT）+ `lld-link`，产物为 `target/x86_64-pc-windows-msvc/release/Integrity.exe`。交叉构建时通过 `GPUI_SHADERS_DIR` 提供预先用 `fxc.exe` 编译好的 16 个 `.cso` 着色器（来自 Windows 上同版本 `gpui_renderer_d3d11` 的 `OUT_DIR`）。

`build.rs` 在 Windows 目标下按 `RC` 环境变量、`llvm-rc`、PATH 中的 `rc.exe`、Windows SDK 的 `rc.exe` 顺序查找资源编译器，将 `assets/windows/app.rc` 编译到 `OUT_DIR/resources.res` 并通过 `rustc-link-arg-bins` 链入，生成物不入库；版本号 2.1.3 写入 `app.rc`，图标源文件为 `assets/app.svg`（可用 `scripts/gen_assets.py` 重新生成 `assets/app.ico`、`assets/windows/app.ico` 与 `assets/icon64.png`）。

构建时通过 `--remap-path-prefix` 重映射编译路径，产物内的 panic 位置信息不携带构建机的绝对路径（依赖统一映射到 `/dep/...`，本项目映射到 `/integrity/...`）。

### Linux 本地运行（开发）

```bash
VK_ICD_FILENAMES=/nonexistent/icd.json cargo run
```

Linux 后端为 GPUI + wgpu（X11/Wayland），强制 GL 后端可避免部分虚拟机/无 GPU 环境下的 Vulkan 软件渲染问题。文件选择对话框依赖 `xdg-desktop-portal`。

## 测试

```bash
cargo test --lib
```

覆盖：标准测试向量、流式分块与一次性摘要对拍（14 种长度 × 9 种分块）、取消、文件变动中断、清单解析与导出往返、路径遍历/绝对路径/控制字符拦截、非法 UTF-8、GNU coreutils 真实对拍（`sha256sum -c`）、按文件/整批导出与清单命名去重。

## 许可

[MIT](LICENSE-MIT) © Integrity contributors
