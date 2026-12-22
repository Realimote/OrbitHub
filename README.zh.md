<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/orbit-hub-dark.svg">
  <img src="docs/assets/orbit-hub-light.svg" width="96" height="96" alt="Orbit Hub 应用图标">
</picture>

# Orbit Hub · 环聚

**Windows 11 上的星环启动器：按下 Win，转到你要的东西。**

[决策清单](DECISIONS.md) · [运行时架构](docs/ARCHITECTURE.md) · [交互设计](docs/UX.md) · [路线图](docs/ROADMAP.md) · [English README](README.md)

[Realimote/OrbitHub](https://github.com/Realimote/OrbitHub) · [GitHub Actions](https://github.com/Realimote/OrbitHub/actions) · [发布前计划](docs/ROADMAP.md#phase-4--加固)

> **[Phase 4A 已启动](docs/PHASE-4A.md)，待 Windows 实机验证。** 在星环直接输入可搜索应用、文件和收藏网站。选中网页行才会打开浏览器。已提供每用户安装包和便携包，均为未签名开发版。

[四态设计稿](docs/assets/ring-phase3a.svg) · [Windows 原型手测](docs/PHASE-3D-SMOKE.md)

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

## 技术栈（A-007）

| 层 | 选择 |
|---|---|
| 进程 | 单一非提权 Rust 可执行文件 |
| 界面 | GPUI 0.2.2 |
| 内部接口 | 类型化 Rust 命令和事件 |
| 后端 | Rust（`windows` crate、serde、tokio、notify、reqwest、tracing） |
| 目标 | Windows 11 23H2+（主测 24H2 / 25H2），x64 |
| 打包 | NSIS 每用户 + 便携 ZIP |

前端不直接碰 Win32；所有 Windows 操作都在类型化 Rust 命令和事件后面。见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [DECISIONS.md](DECISIONS.md) | v1 已锁定决策、接受的默认、v0.2 backlog |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | 开发流程、阶段、AI 工作流、完成定义 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | 运行时模型、模块、进程内接口、信任边界、失效模式 |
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

## 仓库结构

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
├── scripts/                   # Windows 交叉编译、手测包与发布打包
├── spikes/                    # Windows 回归探针
└── src/                       # Orbit Hub 与 backend/ 纯逻辑
```

## 开发状态

- **Phase 0 — 设计/文档：** 完成（2026-10-26 审查结案，32 条）。
- **Phase 1 已结案。** 2026-12-18 维护者确认资源管理器复测通过。[验收与交接表](docs/PHASE-1-CLOSEOUT.md)列出剩余实机项目与延期理由。
- **Phase 2 补验中。** [配置版回传](docs/PHASE-2-SMOKE.md)记录 10/10 次获焦，连续 100 次、恢复与性能等仍待验证。
- **Phase 3D 已合并。** 下一步按 [Windows 11 24H2 手测清单](docs/PHASE-3D-SMOKE.md)验证搜索、启动和安装。
- **[Phase 4 发布计划](docs/ROADMAP.md#phase-4--加固)** 分为真机验收、性能测量、交互精修、稳定性回归和发布候选五步。
- **[v0.2 候选](docs/ROADMAP.md#v02--backlog)** 优先评估 List 布局、局部模糊和带签名的自动更新。

在仓库根目录运行 `cargo test --locked --workspace`。Linux 交叉编译使用 `python3 scripts/build-linux.py`，执行 `python3 scripts/package-smoke.py` 生成便携手测包。见[工具链与命令](docs/DEVELOPMENT.md#8-验证命令)。Windows 11 24H2 仅用于运行和手测。

[维护者推送分支与运行 CI 的步骤](docs/DEVELOPMENT.md#推送到-github)

## 许可证与贡献

MIT。**v0.1.0 发布前不接受外部 PR。** Issue 和设计反馈欢迎。之后按 [CONTRIBUTING.md](CONTRIBUTING.md) 的流程。

## 致谢

灵感来自 [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri) 的 Orbit Launcher（Niri + Noctalia V5）。Orbit Hub 是独立的 Windows 项目，与 NyxNiri 无隶属关系。技术栈为 Rust + GPUI。
