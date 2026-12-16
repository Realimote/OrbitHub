<img src="docs/assets/orbit-hub.svg" width="96" height="96" alt="Orbit Hub 应用图标">

# Orbit Hub · 环聚

**Windows 11 上的星环启动器：按下 Win，转到你要的东西。**

[决策清单](DECISIONS.md) · [运行时架构](docs/ARCHITECTURE.md) · [交互设计](docs/UX.md) · [路线图](docs/ROADMAP.md) · [English README](README.md)

> **当前处于 Phase 1b-0。** GPUI 窗口原型已在 Windows 11 24H2 运行，热键获取焦点 105/124，待复测开始菜单场景。Orbit Hub 应用脚手架尚未开始。

**AI 编码代理：** 先读 [`AGENTS.md`](AGENTS.md)，再读 [`DECISIONS.md`](DECISIONS.md)。

## 为什么再做一个启动器？

大多数 Windows 启动器是“列表优先”：输入、模糊匹配、回车。Orbit Hub 保留这套模式，但增加一个**星环优先**的模式，鼠标操作更快：

- **裸 Win** 打开六胶囊主环：Files、Websites、Applications、Terminal、Search、Settings。
- **Win+S** 直接进入 Search 浮层。
- **Ring / List** 是同一后端的两个渲染器。List 类似 KRunner（v0.2 交付），Ring 是产品身份。
- 应用、文件夹、网页、终端、系统设置都在同一个策展模型里。
- 文件搜索走 **Everything → Listary → Explorer**，不内置 NTFS 索引。
- 中英双语、便携模式、按项 UAC、纯本地日志。

## 预览

**应用图标** · [SVG 源文件](docs/assets/orbit-hub.svg) · [Windows ICO，含 11 种尺寸](docs/assets/orbit-hub.ico)

### Windows 运行时架构

[![Orbit Hub Windows 运行时架构](docs/assets/orbit-hub-runtime.png)](docs/diagrams/orbit-hub-runtime.html)

### 星环 / 搜索状态机

[![Orbit Hub 星环 / 搜索状态机](docs/assets/orbit-hub-state.png)](docs/diagrams/orbit-hub-state.html)

两张图都是独立交互 HTML：可缩放、搜索、切深浅色、导出。

## v1（≡ v0.1.0）计划范围

- 六个固定顶层胶囊；名称/图标可改，顺序和数量锁死。
- 星环模式：静态六格、光标处出现、hover/点击、1–6 直达、子环旋转、Esc/Backspace/右键返回。
- Search 浮层：Apps / Files / Websites / Web，完整键盘与鼠标动作。
- 启动：应用（.lnk/.exe/UWP）、文件夹、URL、终端（cmd / PowerShell，普通/管理员）。
- 文件搜索 provider：Everything（IPC）→ Listary 7（HTTP）→ Explorer `search-ms:`。
- 设置页：General、Files、Websites、Applications、Terminal、Search、HotKeys、Appearance（最小版）、关于（最小版）。
- 配置：带版本的 JSON、热重载、导入导出、便携模式。
- Windows 11、x64、NSIS 每用户安装包 + 便携 ZIP。
- 简体中文 / English，运行时切换。

## v1 明确不做

Android、插件系统、AI/网页搜索、剪贴板历史、窗口切换、云同步、微软商店、自动更新、触摸手势、第三方布局主题、Windows Search、Steam/Epic 索引、拖拽到环、最近使用/搜索历史/pin、List 主题（v0.2）、桌面模糊（v0.2）、Everything HTTP。

完整边界和 v0.2 backlog 见 [DECISIONS.md](DECISIONS.md) 与 [docs/ROADMAP.md](docs/ROADMAP.md)。

## 技术栈（计划）

| 层 | 选择 |
|---|---|
| 壳 | Tauri 2 |
| 前端 | React + TypeScript + Vite + Tailwind + Motion + Zustand |
| IPC 类型 | `tauri-specta` |
| 后端 | Rust（`windows` crate、serde、tokio、notify、reqwest、tracing） |
| 目标 | Windows 11 23H2+（主测 24H2 / 25H2），x64 |
| 打包 | NSIS 每用户 + 便携 ZIP |

前端不直接碰 Win32；所有 Windows 操作都在类型化 Tauri 命令/事件后面。见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [DECISIONS.md](DECISIONS.md) | v1 已锁定决策、接受的默认、v0.2 backlog |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | 开发流程、阶段、AI 工作流、完成定义 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 运行时模型、模块、IPC、信任边界、失效模式 |
| [docs/UX.md](docs/UX.md) | 六胶囊、星环/列表行为、搜索浮层、设置 IA、动效 |
| [docs/DATA-MODEL.md](docs/DATA-MODEL.md) | 配置 schema、条目类型、路径、校验、迁移 |
| [docs/SEARCH.md](docs/SEARCH.md) | 应用索引、provider、排序、结果动作、诊断 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Phase 0 → v0.1 → v0.2 → Android |
| [docs/TESTING.md](docs/TESTING.md) | 测试金字塔、Windows 手测矩阵、CI 门禁 |
| [docs/RELEASE.md](docs/RELEASE.md) | 版本、安装包、签名、更新 |
| [docs/SECURITY.md](docs/SECURITY.md) | 威胁模型、钩子安全、提权、配置执行 |
| [docs/GLOSSARY.md](docs/GLOSSARY.md) | Capsule、Item、Ring、Provider、安全模式、Token 主题 |
| [docs/diagrams/](docs/diagrams/) | 两张图的 Archify JSON 源文件 + 生成的交互 HTML |

> 详细文档目前以中文为主；公开前补英文。

## 仓库结构（计划）

```text
.
├── AGENTS.md                  # AI 编码代理说明
├── DECISIONS.md               # 锁定的产品决策
├── README.md / README.zh.md
├── docs/
│   ├── ARCHITECTURE.md
│   ├── DEVELOPMENT.md
│   ├── UX.md
│   ├── DATA-MODEL.md
│   ├── SEARCH.md
│   ├── ROADMAP.md
│   ├── TESTING.md
│   ├── RELEASE.md
│   ├── SECURITY.md
│   ├── GLOSSARY.md
│   ├── assets/
│   └── diagrams/              # Archify JSON 源 + 生成的 HTML
├── docx/                      # 导出的 Word/PDF
├── spikes/                    # Phase 1a 准备：core 纯逻辑 + Windows harness 骨架
└── src/ + src-tauri/          # 脚手架阶段创建
```

## 开发状态

- **Phase 0 — 设计/文档：** 完成（2026-10-26 审查结案，32 条）。
- **Phase 1a — Linux spike 准备：** 完成。在 `spikes/` Cargo 工作区做平台无关纯逻辑 + 217 个 hermetic 单测（钩子分类、session-lock、CommandLineBuilder、配置 schema、排序、provider 报文）；Windows harness 骨架 + log 模板就位。不是应用脚手架。
- **Phase 1b-0 — GPUI 技术栈评估（A-007）。** 维护者在 [2026-12-16 手测](spikes/harness/gpui-window/README.md#windows-11-24h2-smoke-test-2026-12-16)中未察觉异常，日志在 26 次关闭中记录到 4 次焦点归还警告。A-001 仍锁定 Tauri，待验证完成后由维护者裁定是否切换。
- **Phase 1b — Windows 验证。** [第一轮热键测试](spikes/harness/gpui-window/README.md#windows-11-24h2-hotkey-run-2026-12-16)最长连续成功 55 次。先复测开始菜单与连续 100 次唤起，再按[阶段清单](docs/DEVELOPMENT.md#15-phase-1-检查清单)验证选定栈和文件服务。
- **Phase 2 — 脚手架：** Tauri/React 应用、CI、配置、i18n、托盘（1b 结案后；把 `spikes/core/*` 提升进 `src-tauri/`）。
- **Phase 3 — v0.1：** 星环、搜索、provider、设置、终端（List 在 v0.2）。
- **Phase 4 — 加固：** 性能、可访问性、安装包、便携版。

现在刻意没有 `package.json` 和 `src-tauri/`；`spikes/` 只是 Phase 1 准备代码，脚手架落地前不要跑应用构建命令。开发全程在 Linux（A-004）：Windows exe 用 `cargo-xwin` 交叉编译或 CI（`windows-latest`）构建；Windows 11 24H2 只作运行/手测靶机，不装工具链。

## 许可证与贡献

MIT。**v0.1.0 发布前不接受外部 PR。** Issue 和设计反馈欢迎。之后按 [CONTRIBUTING.md](CONTRIBUTING.md) 的流程。

## 致谢

灵感来自 [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri) 的 Orbit Launcher（Niri + Noctalia V5）。Orbit Hub 是独立的 Windows 项目，与 NyxNiri 无隶属关系。技术栈为 Tauri、React、Rust。
