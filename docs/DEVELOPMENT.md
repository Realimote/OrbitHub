# 项目开发流程

> 状态：Phase 1b-0 的 24H2 热键复测为 105/124，待验证开始菜单已展开时的焦点获取。应用脚手架尚未开始。
> 本文是 Orbit Hub 的日常开发手册。产品决策以 [`../DECISIONS.md`](../DECISIONS.md) 为准。

---

## 1. 原则

1. **决策先行。** 先读 `DECISIONS.md`，再写代码；冲突时停下来问，不静默改设计。
2. **先 spike 后铺量。** Win 钩子和透明窗口是成败点，先用最小实验验证，再搭 UI。
3. **小步提交。** 一个提交只做一件事；能单独回滚。
4. **文档是完成的一部分。** 行为/配置/IPC/UI 变了，对应文档必须同步。
5. **AI 可以写，人必须审。** Vibe coding 提高速度，不降低验证标准。
6. **Windows 行为只能在 Windows 上验收。** Linux 上的构建不等于 Windows 可用。

---

## 2. 当前阶段

- **Phase 0 — 设计/文档：完成（2026-10-25）；设计审查修订（2026-10-26，32 条结案：DI-01..27 + N1..N5）。**
- **Phase 1a — Linux spike 准备：完成（2026-11-22）。** `spikes/` 工作区三个纯逻辑 crate + 217 hermetic 单测；仍无 `package.json` / `src-tauri/` 应用脚手架。
- **开发方式（A-004，2026-11-22 修订）：全部开发在 Linux**，用 `cargo-xwin` 交叉编译 / CI `windows-latest` 出 Windows 包；Windows 11 24H2 只作运行时/手测靶机（零工具链）。
- **Phase 1b-0 — GPUI 栈决策进行中（A-007）。** [2026-12-16 手测](../spikes/harness/gpui-window/README.md#windows-11-24h2-smoke-test-2026-12-16)确认 exe 可运行。[第一轮日志](../spikes/harness/gpui-window/README.md#windows-11-24h2-hotkey-run-2026-12-16)未达到连续焦点要求，下一步按[清单](#15-phase-1-检查清单)定向复测。

---

## 3. 阶段计划

### Phase 1 — 两轮集中手测

**第一轮决定技术栈，第二轮验证选定栈并结案。** 一轮指从 Linux 带一批产物到 Windows 11 24H2 集中验证，期间可按需注销、重启。两轮是 2026-12-16 初测后的计划，遇到阻塞问题可追加定向复测。

- 先在 Linux 并行准备钩子和 provider。复用 `gpui-window` 已有的钩子、托盘和窗口，避免在 `win-hook` 里再写一套。沿用 `provider-icon` 的 Shell 图标探针。
- A-007 约 2 个工作日。维护者裁定后才做 1.2，选 GPUI 就沿用原型，未通过则按 A-001 用 Tauri。只做选定栈的设置窗口和状态展示。
- 1.1 / 1.2 / 1.3 各有 3 / 3 / 2 个工作日的时间盒，可提前结束。按[路线图](ROADMAP.md#phase-1--技术-spike)分别验收，具体操作见 [§15](#15-phase-1-检查清单)。每个 spike 每天一页记录，重复证据引用一次即可。

### Phase 2 — 脚手架

1b 结案后，将 `spikes/core/*` 的平台、配置、搜索与 provider 逻辑移入正式后端。按 A-001/A-007 的结论搭一套脚手架，接入 CI、配置读写与迁移、热重载、双语 catalog、主题 token、日志、托盘、单实例和安全模式。用热键唤起 Ring 空壳验证整条路径。

### Phase 3 — 按用户操作分批开发

| 批次 | 一次跑通的操作 | 一起验证的功能 |
|---|---|---|
| 配置与星环 | 在设置中添加条目，重启后从星环打开 | 六胶囊、子环、键盘导航、四类条目编辑、图标与缓存、双语、主题和设置页 |
| 搜索与启动 | 输入查询，选择结果并打开目标 | 应用索引、分组与拼音首字母、IME、文件 provider 与降级、Web、四个终端及管理员启动 |
| 交付 | 从安装版和便携版分别启动 | NSIS、ZIP、数据目录、升级与卸载保留配置 |

每批可拆成小提交。纯逻辑和布局计算在 Linux 验证，原生交互合并到该批的端到端手测。完整功能范围见 [ROADMAP Phase 3](ROADMAP.md#phase-3--v01-功能)。

### Phase 4 — 加固与发布

在同一候选版本上完成[完整手测矩阵与性能测量](TESTING.md#5-windows-手测矩阵)，覆盖崩溃恢复、诊断、键盘可达、焦点、对比度及减少动效。同步文档、截图、README，按[发布清单](RELEASE.md#6-发布前检查)交付 v0.1.0。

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
6. **更新文档**：行为、配置、IPC、UI、决策。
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
- 检查是否绕过了 IPC（前端直接调 Win32）。
- 检查是否硬编码了颜色/文案。
- 检查测试是否真的覆盖验收标准。
- 运行命令；不要相信“已经通过”的口头声明。

### 6.4 视觉迭代

[应用图标](UX.md#11-应用图标)已定稿。Phase 2 将 [多尺寸 ICO](assets/orbit-hub.ico) 接入正式可执行文件和托盘，Phase 3 交付批次接入 NSIS 安装程序与快捷方式。当前 GPUI 探针仍使用系统默认托盘图标。

- Phase 1b-0 的 GPUI 页面只辅助验证触发、显示与焦点。A-007 裁定后，1.2 在选定栈搭可缩放设置测试窗，联测 provider 状态和图标。
- 1b 结案后，Phase 2 先搭 Ring 空壳、双语和主题 token。Phase 3 第一批“配置与星环”集中完善胶囊排布、图标、子环、设置页和动效，第二批完善搜索输入与结果浮层。Phase 4 复核对比度、减少动效与性能。
- 若选 GPUI，在 Rust 视图迭代；若保留 A-001，在 Vite/浏览器迭代；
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
| Arch Linux（当前开发机，与 Win11 双系统） | **全部开发**：Rust 编码/单测、`spikes/core/*` 纯逻辑单测、`cargo-xwin` 交叉编译 Windows exe、文档、图；（A-001 Tauri 栈时）Vite/浏览器 UI |
| Windows 11 24H2（同一台机器，真机） | **仅运行时/手测靶机，零工具链**：钩子、UAC、多屏、IME、焦点、安装包手测；不在其上开发（A-004） |
| GitHub Actions `windows-latest` | CI、NSIS/便携 ZIP、发布草稿；GPUI 栈时也可在此出 exe |
| 可选 VM | 仅参考性冒烟，不能替代真机行为验证（A-004） |

工具链（脚手架落地时锁定版本）：

- Rust stable、`cargo fmt`、`clippy`；`cargo-xwin` + `x86_64-pc-windows-msvc` target（Linux 交叉编译 Windows，A-004）；
- （A-001 Tauri 栈）Node.js 22 LTS+、pnpm、Tauri 2 CLI、WebView2（Windows 11 自带）；
- （A-007 GPUI 候选，pending-spike）`gpui` 0.2.2 + `windows` crate；无 Node/WebView2。

---

## 8. 验证命令

脚手架落地后按 `package.json` / `Cargo.toml` 校准；当前只是计划：

```bash
pnpm install
pnpm lint
pnpm exec tsc --noEmit
pnpm test
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
pnpm tauri build
```

**Phase 1 — `spikes/` 工作区（Linux）：**

```bash
cd spikes
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
```

core 单测不联网、不碰真实系统。Linux 默认目标只编译 harness 的非 Windows 路径，还需构建 Windows 目标。

**Phase 1b — 从 Linux 构建 Windows 探针（在 `spikes/` 下）：**

```bash
# 一次性：装 Windows target + cargo-xwin（需可写 RUSTUP_HOME/CARGO_HOME）
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin --locked
# GPUI 0.2.2 需嵌入着色器与 DPI 清单（Python 3、llvm-rc）
python3 harness/gpui-window/build-linux.py
# 文件搜索服务和图标控制台探针
cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon
```

GPUI 0.2.2 的原生构建脚本仅在 Windows 主机生成 Release 着色器。Linux 脚本在临时副本中嵌入源码，由 Windows 运行时编译。调试版依赖开发机上的着色器文件，不用于真机分发。也可用 [CI](../.github/workflows/windows-build.yml) 的原生 Release 产物。记录构建来源，按[真机操作说明](../spikes/harness/gpui-window/README.md)收集日志。

最低合并门槛（前端命令在对应脚手架落地后适用）：

- `tsc`、lint、Vitest、`cargo test` 全绿；
- `cargo fmt` / `clippy -D warnings` 干净；
- Windows 原生行为有手测记录；
- 没有新增 warning / secret / v0.2 代码。

---

## 9. 完成定义（DoD）

任务只有满足以下条件才算完成：

- [ ] 验收标准逐条满足；
- [ ] 相关测试新增/通过；
- [ ] `tsc` / lint / fmt / clippy / test 通过；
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

### Linux 准备（Phase 1a，本机）— 完成（2026-11-22）

- [x] `spikes/core/platform-logic`：钩子分类、session-lock/clean-exit/安全模式、CommandLineBuilder 单测通过（74）；
- [x] `spikes/core/data-logic`：配置校验/迁移/round-trip、排序/matchTier/去重/拼音首字母单测通过（89）；
- [x] `spikes/core/provider-logic`：Everything IPC 封装、Listary 类型/URL、Explorer URL、探测缓存/退避单测通过（54，hermetic）；
- [x] `cargo test --workspace`（217）/ `fmt` / `clippy -D warnings` 全绿；
- [x] 三个 harness 骨架 + README + log 模板就位；
- [x] core 不依赖 Windows API；不搭 Tauri 脚手架。

### 切换到 Windows 前的 Linux 准备

- [x] 2026-12-16 确认 GPUI 可在 24H2 运行。26 次关闭中有 4 次未确认焦点归还。初测计时只到显示调用完成。
- [x] 探针已接入触发来源、焦点计数、关闭与归还结果、首帧回调延迟、空闲工作集统计。真机验收仍待执行。
- [x] 接入 `platform-logic` 会话判定、托盘暂停与恢复、正常退出和钩子重装。真机验收仍待执行。
- [x] [provider-icon](../spikes/harness/provider-icon/README.md) 已接入显式本机 Test、缓存与退避、Explorer 手动动作，离线测试覆盖成功、拒绝、超时、失效与恢复。真实响应和选定栈的设置页仍待验证。
- [x] 2026-12-16 第一轮日志已按编号复核。热键获取 105/124、最长连续 55 次，成功显示后的焦点归还 22 次即时、83 次延迟、3 次主动跳过。已调整开始菜单切换、重试、计数和重复 Win+S 路由，等待新包复测。
- [x] [§8](#8-验证命令) 工作区检查、Windows x64 Release 构建及复测包校验通过。GPUI 和 provider 探针 SHA256 前 12 位分别为 `a6d06b035784` 和 `9d9e3070d690`。
- [ ] 在 Windows 新目录解压复测包，准备测试文件和录屏。

### 第一轮 · GPUI 和 Hook（A-007、1.1）

- [ ] **先复测开始菜单和焦点归还。** 鼠标打开 Windows 开始菜单，分别用 Win、Win+S 唤起，检查菜单收起、焦点、关闭后不重开菜单和输入去向。从文本编辑器唤起，分别用 Esc、裸 Win、窗口内点击关闭，不再点鼠标直接打字。核对警告和实际输入去向。另点窗口外应用，确认它收到点击并保留焦点。
- [ ] **连续用热键唤起 100 次。** 从隐藏状态用裸 Win 和 Win+S 唤起，每次验证前台与键盘焦点后关闭。同步检查卡键、Start 闪现，记录首帧延迟。失败、漏触发也计入尝试，要求焦点 100/100。托盘、关闭动作及此前 26 次显示不计入。另测焦点失败重试一次后不显示并提示。
- [ ] **验证窗口与入口。** 按 [A-007](../DECISIONS.md) 检查透明、无边框、环大小、置顶、不占任务栏、光标定位与工作区边缘，尽量一次覆盖 1440p/4K、100/150/200% DPI。确认透明区吞掉点击。在连续唤起时核对 Win+S 路由，另测 Alt+Space 和托盘，再按 [TESTING §6](TESTING.md#6-性能检查) 记录延迟和隐藏 5 分钟后的 RSS。
- [ ] **Hook。** 按 [TESTING §5.1](TESTING.md#51-钩子) 补测组合键、冲突降级、IME、全屏、提权、RDP、自愈和安全模式。把锁屏、睡眠、注销、关机和重启放最后。探针尚未支持的项目留到第二轮。
- [ ] 维护者按六项判据裁定 A-007，记录结论后再开始 1.2。若数据不足，标明缺项并在时间盒内定向补测。到期按 A-007 失败方案处理。

### 第二轮 · Window、Provider 与图标（1.2、1.3）

- [ ] **Window。** 用选定栈验证可缩放的设置窗口、无闪烁、显示器与 DPI 缺项，以及 [TESTING §5.2](TESTING.md#52-窗口) 的受影响路径。若改用 Tauri，重新验证窗口、热键焦点、点击和性能，内存计入 WebView2 子进程。
- [ ] **Provider。** 在同一设置窗口检查 Everything IPC（正常、未运行、提权受限）、Listary API 开关、两者均不可用、Explorer 兜底和缓存退避。用同一批样本核对 Shell 图标、慢路径占位、UWP、布局稳定性，以及手动添加或刷新网站时的 favicon 缓存与字母头像。控制台探针可提前核对服务协议和部分 Shell 图标。
- [ ] **收尾。** 补齐 Hook 待验项，按 [TESTING §5](TESTING.md#5-windows-手测矩阵) 复测改动影响的路径。各项记录结论与录屏，维护者分别裁定。所有 P0/P1 依 Q-009 结案后才启动 Phase 2。
