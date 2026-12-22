# 项目开发流程

> 2026-12-22 进入 [Phase 4A 真机验收](PHASE-4A.md)。[Phase 2 回传记录与补验](PHASE-2-SMOKE.md)继续独立跟踪。
> 本文是 Orbit Hub 的日常开发手册。产品决策以 [`../DECISIONS.md`](../DECISIONS.md) 为准。

---

## 1. 原则

1. **决策先行。** 先读 `DECISIONS.md`，再写代码；冲突时停下来问，不静默改设计。
2. **先 spike 后铺量。** Win 钩子和透明窗口是成败点，先用最小实验验证，再搭 UI。
3. **小步提交。** 一个提交只做一件事；能单独回滚。
4. **文档是完成的一部分。** 行为/配置/接口/UI 变了，对应文档必须同步。
5. **AI 可以写，人必须审。** Vibe coding 提高速度，不降低验证标准。
6. **Windows 行为只能在 Windows 上验收。** Linux 上的构建不等于 Windows 可用。

---

## 2. 当前阶段

- **Phase 0 — 设计/文档：完成（2026-10-25）；设计审查修订（2026-10-26，32 条结案：DI-01..27 + N1..N5）。**
- **Phase 1a — Linux spike 准备：完成（2026-11-22）。** `spikes/` 工作区三个纯逻辑 crate + 217 hermetic 单测，现已迁入根工作区。
- **开发方式（A-004，2026-11-22 修订）：全部开发在 Linux**，用 `cargo-xwin` 交叉编译 / CI `windows-latest` 出 Windows 包；Windows 11 24H2 只作运行时/手测靶机（零工具链）。
- **Phase 1b 已结案。** 选定 Rust + GPUI（A-007）。维护者已确认资源管理器只打开一次并显示结果。
- **Phase 3D 功能开发收尾，Phase 4A 已启动。** 产品已接入应用索引、搜索输入与结果、文件服务、网站图标、设置和打包。继续复测 [3C 外观与启动](PHASE-3C-SMOKE.md)，并在同一候选版本执行 Phase 4 原生行为和性能矩阵。

---

## 3. 阶段计划

### Phase 1 — 两轮集中手测

**第一轮决定技术栈，第二轮验证选定栈并结案。** 一轮指从 Linux 带一批产物到 Windows 11 24H2 集中验证，期间可按需注销、重启。两轮是 2026-12-16 初测后的计划，遇到阻塞问题可追加定向复测。

- 先在 Linux 并行准备钩子和 provider。复用 `gpui-window` 已有的钩子、托盘和窗口，避免在 `win-hook` 里再写一套。沿用 `provider-icon` 的 Shell 图标探针。
- A-007 选型时间盒约 2 个工作日，已结案。1.2 在现有 GPUI 原型上验证设置窗口和状态展示。
- 1.1 / 1.2 / 1.3 各有 3 / 3 / 2 个工作日的时间盒，可提前结束。按[路线图](ROADMAP.md#phase-1--技术-spike)分别验收，具体操作见 [§15](#15-phase-1-检查清单)。每个 spike 每天一页记录，重复证据引用一次即可。

### Phase 2 — 脚手架

- 首版已将三个纯逻辑 crate 迁入 `src/backend/`。根工作区构建 `OrbitHub.exe`，与探针共享原生控制器。已接入启动配置和备份、双语、主题、托盘、单实例、会话保护与六胶囊空壳。
- 已接入配置热重载、`config-changed` 事件、快捷键配置和本地滚动日志。配置版回传 10/10 次获焦，已观察拒绝无效配置与后续有效变更。该阶段设置窗只读，搜索仅占位。
- 退出前要求 Windows CI 通过，在 24H2 验证配置读写和热键显示空壳，并记录[交接表](PHASE-1-CLOSEOUT.md)中的本阶段回归和性能。

### Phase 3 — 按用户操作分批开发

首批先做 3A，核对[四态设计稿](assets/ring-phase3a.svg)、指向反馈、子环、键鼠回退和搜索预览。24H2 复核后迭代，再接入条目编辑与启动。

| 批次 | 一次跑通的操作 | 一起验证的功能 |
|---|---|---|
| 配置与星环 | 在设置中添加条目，重启后从星环打开 | 六胶囊、子环、键盘导航、四类条目编辑、图标与缓存、双语、主题和设置页 |
| 搜索与启动 | 输入查询，选择结果并打开目标 | 应用索引、分组与拼音首字母、IME、文件 provider 与降级、Web、四个终端及管理员启动 |
| 交付 | 从安装版和便携版分别启动 | NSIS、ZIP、数据目录、升级与卸载保留配置 |

每批可拆成小提交。纯逻辑和布局计算在 Linux 验证，原生交互合并到该批的端到端手测。完整功能范围见 [ROADMAP Phase 3](ROADMAP.md#phase-3--v01-功能)。

### Phase 4 — 加固与发布

按 [4A–4E 执行计划](ROADMAP.md#phase-4--加固)推进。先从 [3D 手测表](PHASE-3D-SMOKE.md)记录基线，每个问题附构建标识、复现步骤、预期、实测和修复后结果。用同一候选构建完成[完整手测矩阵与性能测量](TESTING.md#5-windows-手测矩阵)，按[发布清单](RELEASE.md#6-发布前检查)交付 v0.1.0。

### v0.2（不在 v1）

自动更新、Windows Search sidecar、List 主题（含读屏逃生舱）、局部 Acrylic 模糊、favicon `<link>` 解析、条目拖拽排序、全拼、拖拽添加、recents/pin、Steam/Epic、token 主题包、每项浏览器、替代文件管理器、Playwright E2E、arm64。

### Android

不同技术栈、不同仓库；等 Windows 版成熟后再讨论。本仓库不包含 Android 代码。

---

## 4. 日常工作流

每个任务按这个顺序：

1. **选任务**：milestone/issue，确认在 v1 范围内。
2. **读契约**：`DECISIONS.md` + 相关 docs（UX/ARCH/DATA/SEARCH）。
3. **写计划**：1–2 句目标；列出要改的文件；列出验证命令；列出风险。
4. **实现最小切片**：先让主路径工作，再加边界。
5. **验证**：运行当前阶段适用的自动检查。涉及 Windows 原生行为时，把受影响用例列入最近一轮手测，验证前标为待验。
6. **更新文档**：行为、配置、接口、UI、决策。
7. **自审 diff**：范围、死代码、secret、v0.2 泄漏。
8. **提交/分支**：Conventional Commits；必要时开 PR（v1 前仅维护者）。
9. **记录手测**：Windows 版本、UAC 状态、结果。

---

## 5. 分支、提交、版本

- 主干开发：`main` 保持可构建。
- 分支：`spike/...`、`feat/...`、`fix/...`、`docs/...`；一个分支只做一件事。
- 提交：Conventional Commits，例如：
  - `feat(ring): add cursor-centered placement`
  - `fix(hook): mask start menu on Win+S`
  - `docs(decisions): lock v1 search provider order`
- 不 force-push `main`；不 `reset --hard` / `clean -fdx` 未经确认。
- 版本：SemVer；`CHANGELOG.md` 用 Keep a Changelog；tag `v0.x.y`。
- v1 前不收外部 PR；维护者仍走分支 + 自审。

### 推送到 GitHub

仓库为 [Realimote/OrbitHub](https://github.com/Realimote/OrbitHub)。从仓库根目录检查远程地址与当前分支。

```bash
git remote -v
git branch -vv
git fetch origin
git status --short --untracked-files=all
git diff --check
```

SSH 地址为 `git@github.com:Realimote/OrbitHub.git`，HTTPS 地址为 `https://github.com/Realimote/OrbitHub.git`。旧克隆若仍指向改名前的仓库，可按当前认证方式执行 `git remote set-url origin git@github.com:Realimote/OrbitHub.git` 或 `git remote set-url origin https://github.com/Realimote/OrbitHub.git`。已有工作分支可继续使用。

以下以从 `main` 新建路线图整理分支为例。按 [§8](#8-验证命令)验证改动，按实际范围调整暂存路径，检查差异并排除密钥、日志和构建产物。

```bash
git switch -c docs/phase4-roadmap
git add -- README.md README.zh.md CHANGELOG.md AGENTS.md docs/ROADMAP.md docs/DEVELOPMENT.md
git diff --cached --check
git diff --cached --stat
git diff --cached
```

核对后提交并推送当前分支。若远端已有同名分支且拒绝推送，先检查分叉提交，避免强制覆盖。

```bash
git commit -m "docs: outline Phase 4 acceptance and v0.2 priorities"
git push -u origin HEAD
```

在 [GitHub](https://github.com/Realimote/OrbitHub/compare) 创建目标为 `main` 的维护者 PR。检查差异和 [Windows 构建](https://github.com/Realimote/OrbitHub/actions/workflows/windows-build.yml) 后合并。PR、推送 `main`、推送 `v*` 标签或手动触发会运行工作流。单独推送普通功能分支不会触发。工作流定义了应用、回归探针和安装包三组产物，详见[发布计划](RELEASE.md#5-ci-发布)。开发版无需打标签。


---

## 6. AI / Vibe coding 工作流

### 6.1 上下文包

每次让 AI 改代码，至少给它：

- `AGENTS.md`
- `DECISIONS.md`
- 本任务相关的 `docs/`（架构/UX/数据/搜索）
- 目标文件 + 现有测试
- 验收标准和验证命令

不要只给一句“做个星环”。上下文越短，AI 越容易发明需求。

### 6.2 Prompt 模板

```text
Task: <one sentence>
Constraints: <DECISIONS IDs, platform, v1 only>
Files: <expected files>
Acceptance: <observable behavior + tests>
Verification: <commands to run>
Do not: <v0.2 scope, telemetry, new deps, redesign>
```

### 6.3 审查 AI 产出

- 逐行读 diff；不理解的代码不提交。
- 检查是否偷偷引入 v0.2 功能、网络请求、遥测、提权、第三方主题代码。
- 检查是否绕过了类型化命令（前端直接调 Win32）。
- 检查是否硬编码了颜色/文案。
- 检查测试是否真的覆盖验收标准。
- 运行命令；不要相信“已经通过”的口头声明。

### 6.4 视觉迭代

[应用图标](UX.md#11-应用图标)已定稿。Phase 2 已将[多尺寸 ICO](assets/orbit-hub.ico) 接入正式可执行文件和托盘，Phase 3 交付批次接入 NSIS 安装程序与快捷方式。当前 GPUI 探针仍使用系统默认托盘图标。

- Phase 1b-0 的 GPUI 页面只辅助验证触发、显示与焦点。1.2 用 GPUI搭可缩放设置测试窗，联测 provider 状态和图标。
- Phase 2 先搭 Ring 空壳、双语和主题 token。Phase 3 第一批“配置与星环”集中完善胶囊排布、图标、子环、设置页和动效，第二批完善搜索输入与结果浮层。Phase 4 复核对比度、减少动效与性能。
- 在 Rust 中迭代 GPUI 视图和可单测的状态逻辑；
- 原生窗口/钩子必须在 Windows 24H2 上截图/手测；
- 动效检查 60fps、reduced motion、窗口隐藏暂停；
- 星环几何/动效改动要同时更新 `docs/UX.md`。

### 6.5 防止“AI 改嗨了”

- 一次只让它改一个模块；
- 明确“不要重构无关文件”；
- 变更超过 ~300 行时拆任务；
- 新依赖必须给理由；
- 任何“顺手加的”功能默认拒绝。

---

## 7. 环境与工具

| 环境 | 用途 |
|---|---|
| Arch Linux（当前开发机，与 Win11 双系统） | **全部开发**：Rust 编码/单测、`src/backend/*` 纯逻辑单测、`cargo-xwin` 交叉编译 Windows exe、文档、图；GPUI 视图 |
| Windows 11 24H2（同一台机器，真机） | **仅运行时/手测靶机，零工具链**：钩子、UAC、多屏、IME、焦点、安装包手测；不在其上开发（A-004） |
| GitHub Actions `windows-latest` | 检查 Windows 代码并构建 OrbitHub 和 gpui-window，安装包与发布草稿待接入 |
| 可选 VM | 仅参考性冒烟，不能替代真机行为验证（A-004） |

工具链（脚手架落地时锁定版本）：

- Rust stable、`cargo fmt`、`clippy`；`cargo-xwin` + `x86_64-pc-windows-msvc` target（Linux 交叉编译 Windows，A-004）；
- A-007 固定 `gpui` 0.2.2，平台层使用 `windows` crate。

---

## 8. 验证命令

从仓库根目录执行。Linux 需要 Rust stable、Python 3、llvm-rc 和 cargo-xwin。首次准备时运行 `rustup target add x86_64-pc-windows-msvc` 和 `cargo install cargo-xwin --locked`。

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
```

[手测包](PHASE-3D-SMOKE.md)位于 target/OrbitHub-Phase3D-x64.zip。安装 NSIS 3 后可用 Python 3.11+ 运行 python3 scripts/package-release.py 生成[安装版、便携版和校验文件](RELEASE.md)。

2026-12-21 在 Linux 上完成上述六步。工作区 336 项测试通过，格式、Linux 和 Windows 目标 Clippy 均通过。Windows x64 Release 构建成功。上游 GPUI 0.2.2 的浮点推断和 proc-macro-error2 的未来兼容性仍有提示。另执行以下命令检查未签名开发包。

```bash
python3 scripts/package-release.py
(cd target && sha256sum -c SHA256SUMS.txt)
7z t target/OrbitHub_0.1.0-dev_x64-setup.exe
7z x -so target/OrbitHub_0.1.0-dev_x64-setup.exe OrbitHub.exe | cmp - target/x86_64-pc-windows-msvc/release/OrbitHub.exe
git diff --check
```

NSIS 3.11 生成的安装包为 5,482,991 字节，低于 30 MB 目标。安装包和便携包校验通过，另用 Python zipfile 与 hashlib 逐项核对手测包的 SHA256SUMS.txt。三份程序与构建输出逐字节相同，程序 SHA256 为 `9a7c05c7fd06becf5e354747c6e254a156878bf73696c3640f6e34f2b8955715`。Windows CI、真机安装和行为、工作集与延迟均待验证。

2026-12-22 复跑上述两组命令。340 项测试、格式、两端 Clippy、Windows x64 交叉编译、手测包与 NSIS 3.11 打包、校验及差异检查均通过。上游依赖的兼容性提示仍在。安装包 5,485,898 字节。三个包内程序逐字节一致，SHA256 为 `b8bc19658d316b667ea8555e3a0061489f4359f339e821a8046d41d23377d09d`。程序和安装包均包含新版 ICO 的 11 份图像数据。此次不能验证 Windows 原生交互和性能，重点复测见[本轮修复清单](PHASE-3D-SMOKE.md#本轮修复复测)。

需要单独回归旧探针时再运行以下命令，三步使用同一 CARGO_TARGET_DIR。

```bash
python3 spikes/harness/gpui-window/build-linux.py
cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon
python3 spikes/harness/gpui-window/package-linux.py
```

GPUI 0.2.2 的原生构建脚本仅在 Windows 主机生成 Release 着色器。Linux 脚本在临时副本中嵌入源码，由 Windows 运行时编译。调试版依赖开发机上的着色器文件，不用于真机分发。也可用 [CI](../.github/workflows/windows-build.yml) 的原生 Release 产物。记录构建来源，按[真机操作说明](../spikes/harness/gpui-window/README.md)收集日志。

最低合并门槛：

- `cargo test` 全绿；
- `cargo fmt` / `clippy -D warnings` 干净；
- Windows 原生行为有手测记录；
- 没有新增 warning / secret / v0.2 代码。

---

## 9. 完成定义（DoD）

任务只有满足以下条件才算完成：

- [ ] 验收标准逐条满足；
- [ ] 相关测试新增/通过；
- [ ] Rust fmt / clippy / test 通过；
- [ ] Windows 手测记录（原生行为）；
- [ ] 性能预算未被破坏；
- [ ] 文档已更新（决策/UX/数据/架构/搜索）；
- [ ] 无遥测、无静默提权、无后台联网；
- [ ] 无 v0.2 范围泄漏；
- [ ] Conventional Commit。

---

## 10. 文档维护

- `DECISIONS.md` 是契约；`docs/` 是展开说明；README 是对外概览。
- 行为变化 → 更新 `docs/UX.md` 或 `docs/ARCHITECTURE.md`。
- schema 变化 → 更新 `docs/DATA-MODEL.md` + 迁移。
- provider/ranking 变化 → 更新 `docs/SEARCH.md`。
- 决策变化 → 先改 `DECISIONS.md`，再改文档/图。
- 图：改 `docs/diagrams/*.json`，用 Archify 重生成 `docs/diagrams/` 的 HTML；不要手改 HTML。
- 新文档要加到 `docs/README.md` 索引。

---

## 11. 决策变更流程

1. 在 `DECISIONS.md` 追加一条 dated entry（新 ID 或 superseded 说明）。
2. 写清原因、影响面、迁移、测试、发布影响。
3. 更新相关 `docs/`。
4. 如涉及架构/状态，更新 `docs/diagrams/` 并重生成 HTML。
5. 不删除旧决策；保留历史。

---

## 12. Issue / 里程碑 / 标签

建议标签：

- `area:platform`、`area:ui`、`area:search`、`area:settings`、`area:docs`
- `type:spike`、`type:bug`、`type:feature`、`type:docs`
- `priority:p0`、`priority:p1`、`priority:p2`
- `status:blocked`、`status:needs-design`

里程碑：

- `Phase 1 — spikes`
- `v0.1`
- `v0.2`
- `Android`（未来，不在本仓库）

Issue 模板建议字段：目标、验收、平台、复现步骤、日志、是否 v1 范围。

---

## 13. 发布

见 [`RELEASE.md`](RELEASE.md)。简述：

- NSIS per-user + 便携 ZIP；
- 不签名 + SHA256 + SmartScreen 说明；
- v0.2 才做自动更新；
- tag `v*` 生成 draft release；
- 发布前跑完整手测矩阵。

---

## 14. 当前 Open Questions

2026-10-26 审查的 32 条（DI-01..27 + N1..N5）已全部结案，逐条去向见 [`DEVELOPMENT-ISSUES.md`](DEVELOPMENT-ISSUES.md)。新增范围/冲突先加到本节，再决定是否进 `DECISIONS.md`。

---

## 15. Phase 1 检查清单

> 本节保留当时的操作和路径。未勾选的项未获完整证据，后续以 [Q-009 交接表](PHASE-1-CLOSEOUT.md) 为准。

### Linux 准备（Phase 1a，本机）— 完成（2026-11-22）

- [x] `spikes/core/platform-logic`：钩子分类、session-lock/clean-exit/安全模式、CommandLineBuilder 单测通过（74）；
- [x] `spikes/core/data-logic`：配置校验/迁移/round-trip、排序/matchTier/去重/拼音首字母单测通过（89）；
- [x] `spikes/core/provider-logic`：Everything IPC 封装、Listary 类型/URL、Explorer URL、探测缓存/退避单测通过（54，hermetic）；
- [x] `cargo test --workspace`（217）/ `fmt` / `clippy -D warnings` 全绿；
- [x] 三个 harness 骨架 + README + log 模板就位；
- [x] core 不依赖 Windows API；不搭应用脚手架。

### 切换到 Windows 前的 Linux 准备

- [x] 2026-12-16 确认 GPUI 可在 24H2 运行。26 次关闭中有 4 次未确认焦点归还。初测计时只到显示调用完成。
- [x] 探针已接入触发来源、焦点计数、关闭与归还结果、首帧回调延迟、空闲工作集统计。真机验收仍待执行。
- [x] 接入 `platform-logic` 会话判定、托盘暂停与恢复、正常退出和钩子重装。真机验收仍待执行。
- [x] [provider-icon](../spikes/harness/provider-icon/README.md) 已接入显式本机 Test、缓存与退避、Explorer 手动动作，离线测试覆盖成功、拒绝、超时、失效与恢复。Listary 正常响应和选定栈的设置页仍待验证。
- [x] 2026-12-16 第一轮日志已按编号复核。热键获取 105/124、最长连续 55 次，成功显示后的焦点归还 22 次即时、83 次延迟、3 次主动跳过。已调整开始菜单切换、重试、计数和重复 Win+S 路由，后续结果见下。
- [x] [§8](#8-验证命令) 工作区检查、Windows x64 Release 构建及复测包校验通过。GPUI 和 provider 探针 SHA256 前 12 位分别为 `a6d06b035784` 和 `9d9e3070d690`。
- [x] [24H2 定向复测](../spikes/harness/gpui-window/README.md#windows-11-24h2-retest-2026-12-16)已复核。失败编号 1、5–8，均为 attach 错误 5，未命中旧版开始菜单识别。无未确认归还。Everything 返回 8 条，Listary 超时，详见 [1.3 记录](../spikes/harness/provider-icon/README.md)。
- [x] 新版按系统路径或包族核实开始菜单和焦点子窗口，等待前台切换，环中心显示连续计数。1.3 接入 256 px Shell 图标请求、回退和 Listary 超时分类。
- [x] Linux 工作区 251 项测试、格式、Clippy 和两个 Windows 目标探针的 Clippy 通过。交叉编译复测包 `OrbitHub-24H2-focus-x64.zip` 已校验，GPUI 和 provider 探针 SHA256 前 12 位分别为 `0d527a25d948` 和 `3532f6dd2784`。
- [x] 已分开核对 start.log 和 focus.log。普通窗口 116/116，114 次确认归还，2 次点外跳过。原生开始菜单组 3/12，另有两次兜底入口成功。Listary 确认连接阶段超时，四行图标均取得结果。
- [x] 构建 `4ed7d4d8f803` 仍有 9 次开始菜单失败，已移除定向 Esc。Everything 单独测试返回 8 条，17 ms，未探测 Listary。
- [x] `OrbitHub-24H2-game-mode-x64.zip` 已校验。GPUI 构建 `a769e8749e85`，Everything 探针沿用 `8da01a2d1c0a`。工作区通过 254 项测试、格式及 Clippy 检查。先运行 `1-start.cmd`，退出后运行 `5-game.cmd`，再用 `2-focus.cmd` 做普通窗口回归。
- [x] 24H2 构建 `a769e8749e85` 普通窗口连续 100/100，开始菜单测试记录 5 次放行。游戏日志 26/29，编号 4、6、7 误入焦点路径。维护者裁定 A-007 替代 A-001，1b-0 结案。
- [x] `OrbitHub-24H2-game-handoff-x64.zip` 使用 GPUI 构建 `582a1f425434`，补充独立前台宿主判断及游戏切换保护。Linux 工作区 258 项测试，格式、Clippy、Windows x64 交叉编译通过。
- [x] 2026-12-17 复核 [24H2 构建 582a1f425434](../spikes/harness/gpui-window/README.md#handoff-retest-2026-12-17)。6 次游戏切换保护期间未见新编号，原生开始菜单组 4 次放行。普通窗口 100/100，首帧 p50/p95 16.610/22.720 ms，空闲工作集 63.74 MiB。缺少录屏与环境明细，未据此结案。
- [x] [联合探针](../spikes/harness/gpui-window/WINDOW-PROVIDER.md)接入游戏相对时间、窗口几何、设置窗、服务状态、图标与显式网站刷新。Linux 265 项测试通过，Windows x64 Release 构建 GPUI `b05a042b4d84`、控制台 `24243dbc9fe7`。
- [x] 2026-12-18 复核 [24H2 联合包](../spikes/harness/gpui-window/README.md#joint-retest-2026-12-18)。裸 Win 23/23，150% 四角定位一致。编号 23 关闭时跳过了请求的焦点归还。解锁、定时重装和设置窗尺寸恢复有记录。[服务与图标](../spikes/harness/provider-icon/README.md#joint-retest-2026-12-18)中 Everything 停启与缓存符合预期，Explorer 调用失败，网站图标未载入。
- [x] Linux 验证通过 267 项测试、格式及两目标 Clippy。收尾包 `OrbitHub-24H2-closeout-x64.zip` 含 GPUI `2e48be87e2f5` 和控制台 `cca3d4635ba4`，包内 12 项 SHA256 全部匹配。
- [x] 2026-12-18 复核[收尾包三份日志](../spikes/harness/gpui-window/README.md#closeout-retest-2026-12-18)。5/5 次获取焦点，4 次确认归还，1 次点外主动跳过。异常退出后进入安全模式，正常退出和系统会话结束后均恢复接管。Everything 空结果返回 0 条。[Explorer 四次路径错误 3](../spikes/harness/provider-icon/README.md#explorer-retest-2026-12-18)，未见 IPC 拒绝记录。实际输入和点击去向仍需画面确认。
- [x] 24H2 控制台 `c2cf6c54d51b` 的 `8-explorer.cmd` 复测已成功。错误 3 后 MyComputerFolder 请求获受理，维护者确认只开一次且有搜索结果。地址栏范围与查询词留至 Phase 3。
- [ ] 1.1 用 `5-game.cmd` 复核自动与自选游戏、立即及延迟重复按键和返回游戏时的 Alt+Space 恢复时机。用 `1-window.cmd` 核对菜单放行与实际输入去向，连续焦点测试独立用 `7-focus.cmd`。
- [ ] 在 24H2 按 [TESTING §5.1](TESTING.md#51-钩子) 核对菜单放行、游戏模式、恢复和组合键。记录录屏、硬件、电源模式、UAC 和服务版本。

### 第一轮 · GPUI 和 Hook（A-007、1.1）

- [ ] **先复测开始菜单和焦点归还。** 开始菜单打开时应与暂停接管时的系统行为一致。关闭后用 Win、Win+S 唤起，分别用 Esc、裸 Win、窗口内点击关闭，直接打字检查输入去向。点外关闭后确认目标收到点击。
- [ ] **连续用热键唤起 100 次。** 从隐藏状态用裸 Win 和 Win+S 唤起，每次验证前台与键盘焦点后关闭。同步检查卡键、Start 闪现，记录首帧延迟。失败、漏触发也计入尝试，要求焦点 100/100。托盘、关闭动作及此前 26 次显示不计入。另测焦点失败重试一次后不显示并提示。
- [ ] **验证窗口与入口。** 按 [A-007](../DECISIONS.md) 检查透明、无边框、环大小、置顶、不占任务栏、光标定位与工作区边缘，尽量一次覆盖 1440p/4K、100/150/200% DPI。确认透明区吞掉点击。在连续唤起时核对 Win+S 路由，另测 Alt+Space 和托盘，再按 [TESTING §6](TESTING.md#6-性能检查) 记录延迟和隐藏 5 分钟后的 RSS。
- [ ] **Hook。** 按 [TESTING §5.1](TESTING.md#51-钩子) 补测组合键、冲突降级、IME、全屏、提权、RDP、自愈和安全模式。把锁屏、睡眠、注销、关机和重启放最后。探针尚未支持的项目留到第二轮。

### 第二轮 · Window、Provider 与图标（1.2、1.3）

- [ ] **Window。** 用选定栈验证可缩放的设置窗口、无闪烁、显示器与 DPI 缺项，以及 [TESTING §5.2](TESTING.md#52-窗口) 的受影响路径。承接 A-007 未验收的透明区点击、窗外点击、焦点归还、实际输入去向及性能复测。
- [ ] **优先验证 Everything IPC。** 日常用 `provider-icon.exe --everything` 独立测试，不依赖 Listary。先覆盖正常、空结果、未运行、提权受限、缓存退避及恢复。在选定栈的设置窗口核对状态提示和手动 Explorer 兜底，按 [TESTING §6](TESTING.md#6-性能检查) 的口径记录 Everything 热查询首屏耗时。
- [ ] **Listary 兼容性。** 保留 S-002 至 S-004 的优先级和诊断。使用可用的 API 环境单独验证开关、端口、超时和回退。没有可用环境时记录缺项，按 Q-009 处理。日常开发不要求购买 Listary。
- [ ] **图标。** 用同一批样本核对 Shell 图标、慢路径占位、UWP 与布局稳定性。favicon 刷新和缓存按 P2 留到 Phase 3 Websites，已有字母头像兜底，不影响本地启动与搜索。添加或显式刷新成功后应能从缓存重读，失败应保留字母头像。
- [x] **收尾。** 2026-12-18 维护者确认进入 Phase 2。三项分别记录结论，剩余验证按 P2 交接，未补记缺失录屏。
