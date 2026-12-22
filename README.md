# PulseMark

> **混合模式文档转 Markdown 桌面应用 + CLI（Rust + GPUI Kit）**  
> 延续本人项目 [AGY-markitdown](https://github.com/NoxiousKoala1/AGY-markitdown) 的文档转换工作流，底层可选调用上游 [microsoft/markitdown](https://github.com/microsoft/markitdown) CLI 兜底；界面体系参考并复用本人参与协作（负责部分外观/UI 及绝大部分动效）的 [PulseUART](https://github.com/LiuLiu-QAQ/PulseUART)（打包与发布规范同源）。

## ✨ 核心特性

- **双模式单文件**：
  - **无参数启动** → 原生桌面 GUI（基于 `gpui-kit`，深色 / 浅色双主题、文档转换、批量转换、历史记录、关于页与设置页；异步原生文件/目录对话框、侧栏拖拽调宽、快捷键 `Ctrl+O` / `Ctrl+Enter` / `Ctrl+S` 与窗口位置记忆）；
  - **带参数启动** → 高速 CLI（Windows Release 下自动 `AttachConsole` 挂载父终端输出）。
- **混合转换引擎**：
  - **内置纯 Rust 引擎（默认零依赖，毫秒级）**：支持 `.html`/`.htm`（可选过滤 `<nav>`/`<footer>`/`<aside>`）、`.docx`（避免生成空表头行）、`.xlsx`/`.xls`/`.ods`（检测未缓存公式并提示而非静默输出 `NaN`）、`.pptx`（幻灯片标记、表格、演讲者备注）、`.epub`、`.pdf`（文本提取 + 扫描件识别）、`.csv`/`.tsv`、`.json`（扁平对象数组自动转表）、`.xml`/RSS/Atom、`.zip`（带安全限制的递归解析）、以及 HTTP/HTTPS 网页与文档。
  - **可选外部 `markitdown` CLI 兜底**：在 `auto`（默认）模式下，遇到扫描版 PDF、图片 OCR、音视频转写、`.msg`、YouTube 字幕或未知格式时，自动回退到本机安装的 `markitdown` CLI。
- **Windows 静态单文件打包**：
  - `+crt-static` 静态链接 CRT，无需额外安装 VC++ 运行库；
  - `app.rc` + `app.ico` 内嵌图标与版本信息；
  - `rust-ui/build.ps1` 一键产出 `dist/PulseMark.exe` 与 `SHA256SUMS.txt`；
  - GitHub Actions `ci.yml` 与 `release.yml` 自动测试、构建、生成 provenance attestation 并发布 Release。

## 🚀 CLI 用法

```bash
# 单文件转 stdout
pulsemark report.docx

# 单文件保存为指定 .md
pulsemark report.pdf -o report.md

# 输出结构化 JSON（含检测格式、实际使用引擎、耗时、告警）
pulsemark sales.xlsx --json

# 强制纯 Rust 模式 / 外部 CLI 模式
pulsemark article.html --engine builtin --strip-nav
pulsemark scan.pdf --engine external

# 批量递归转换目录并输出到指定目录
pulsemark ./docs -r -o ./docs-md --ext pdf,docx,pptx,xlsx

# 检测本机外部 markitdown CLI 是否可用
pulsemark --detect
```

## 🛠️ 构建与测试

### Windows x64（完整 GUI + CLI 单文件 `.exe`）

```powershell
.\rust-ui\build.ps1
# 跳过测试快速打包：
.\rust-ui\build.ps1 -SkipTests
```

产物位于 `dist\PulseMark.exe`（附带 `SHA256SUMS.txt`、`LICENSE`、`THIRD-PARTY-NOTICES.md`）。

### Linux / 仅核心与 CLI（无 GUI 依赖）

```bash
cd rust-ui
cargo test --no-default-features
cargo build --release --no-default-features
```

## 🧾 许可与说明

- 本项目基于 **GPL-3.0 License** 开源，由 [NoxiousKoala1](https://github.com/NoxiousKoala1) 独立发起与维护。
- **[AGY-markitdown](https://github.com/NoxiousKoala1/AGY-markitdown)**：本人项目，PulseMark 延续其文档转 Markdown 工作流。
- **[PulseUART](https://github.com/LiuLiu-QAQ/PulseUART)**：本人参与的协作项目（本人负责部分外观与 UI 以及绝大部分动效），PulseMark 复用了该套 UI/动效设计体系与 Windows 静态 CRT 构建发布规范。
- **[microsoft/markitdown](https://github.com/microsoft/markitdown)**：上游开源项目，作为可选外部 CLI 兜底引擎使用。
