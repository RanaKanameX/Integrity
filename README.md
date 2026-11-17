<div align="center">

<img src="assets/app.svg" width="96" alt="Integrity Logo"/>

<h1>Integrity</h1>

<p><strong>Windows 本地文件哈希计算与校验工具</strong><br/>
一次读取，同时计算 MD5 · SHA-1 · SHA-256 · SHA-512；<br/>
流式分块处理，超大文件与空文件一样从容。</p>

<p>
<img src="assets/badges/version.svg" alt="version 2.0.0"/>
<img src="assets/badges/license.svg" alt="MIT License"/>
<img src="assets/badges/platform.svg" alt="Windows 10 1803+"/>
<img src="assets/badges/rust.svg" alt="Rust 1.77+"/>
<img src="assets/badges/tauri.svg" alt="Tauri 2"/>
</p>

</div>

---

## 特性

- **流式分块计算**：内存占用恒定为一个分块，GB 级文件不爆内存；一次读取同时喂给全部所选算法。
- **批量任务**：一次选择/拖入多个文件，结果按"一个文件一次操作"记录，点击上方文件列表即可在结果间切换。
- **手动校验**：支持清单文件（兼容 `md5sum / sha1sum / sha256sum / sha512sum -c`，含特殊文件名转义）与手动粘贴预期值两种方式。
- **三态结论**：匹配 / 失败 / 错误，空文件、特殊路径、文件在计算中发生变动等异常统一归类，绝不静默误报。
- **随时取消**：任意阶段可中断，已完成的文件结果正常保留。
- **GNU 清单互通**：导出的清单可直接被 GNU coreutils 的 `sha256sum -c` 等工具识别，反之亦然。
- **双语界面**：中文 / English 即时切换；主题支持 跟随系统 / 浅色 / 深色。
- **便携数据**：设置与历史保存在软件所在目录的 `data\` 子目录（`settings.json`、`history.json`），首次写入自动创建，不写注册表。

## 运行要求

- Windows 10 1803+ / Windows 11，自带 **WebView2 Runtime**（如被企业策略移除，可从 Microsoft 官网安装 Evergreen Runtime）。
- 仅使用系统 DLL，**不联网、不写注册表**（仅读取系统深浅色主题偏好）。

## 架构

```
integrity/            ← 平台无关核心库（可跨平台单元测试）
├── hash.rs           流式分块哈希、多算法一次遍历、取消与变动检测
├── manifest.rs       GNU coreutils 兼容清单解析/导出、路径安全拦截
├── model.rs          设置 / 历史 / 任务结果数据模型
└── util.rs           十六进制分组、大小格式化等

src/                  ← Tauri 桌面壳
├── main.rs           窗口、拖放路由、事件桥接
└── commands.rs       IPC 命令层（选择、计算、校验、导出、历史、设置）

ui/index.html         ← 单文件前端（内联 CSS/JS，无框架、无构建步骤）
```

前端在构建时由 `tauri::generate_context!` 整体内嵌进 exe，最终产物为单个 `Integrity.exe`。

## 构建

### Windows（MSVC）

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release
```

### Linux 交叉编译

```bash
scripts/build-cross.sh
```

脚本使用 `cargo-xwin`（自动拉取 Windows SDK/CRT）+ `lld-link`，产物为 `target/x86_64-pc-windows-msvc/release/Integrity.exe`。

构建时通过 `--remap-path-prefix` 重映射编译路径，产物内的 panic 位置信息不携带构建机的绝对路径（依赖统一映射到 `/dep/...`，本项目映射到 `/integrity/...`）。

图标与版本信息由 `tauri-build`（tauri-winres，纯 Rust 实现）编入 `.rsrc` 资源节，版本号取自 `tauri.conf.json`；图标源文件为 `assets/app.svg`（可用 `scripts/gen_assets.py` 重新生成 `icons/icon.ico`）。

## 测试

```bash
cargo test --lib
```

覆盖：标准测试向量、流式分块与一次性摘要对拍（14 种长度 × 9 种分块）、取消、文件变动中断、清单解析与导出往返、路径遍历/绝对路径/控制字符拦截、非法 UTF-8、GNU coreutils 真实对拍（`sha256sum -c`）。

## 许可

[MIT](LICENSE-MIT) © Integrity contributors
