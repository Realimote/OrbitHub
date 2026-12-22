# Orbit Hub v1 已定决策清单

> 状态：**v1 锁定（2026-10-25）；2026-10-26 设计审查修订**
>  owner：项目维护者
>  适用范围：Windows 11 版 `OrbitHub` 仓库
>  关联图：[运行时架构](docs/diagrams/orbit-hub-runtime.html) · [星环/搜索状态机](docs/diagrams/orbit-hub-state.html)

这份清单是 v1 的契约。`AGENTS.md`、`docs/` 和代码都必须与它一致。

> 2026-10-26 设计审查（DI-01..27 + N1..N5）的结论已并入本清单；逐条去向见 [`docs/DEVELOPMENT-ISSUES.md`](docs/DEVELOPMENT-ISSUES.md)。

**怎么读：**

- `P-` 产品与范围；`A-` 平台与架构；`T-` 触发与安全；`U-` 交互与视觉；
- `D-` 数据与配置；`S-` 搜索与启动；`G-` 设置与本地化；`Q-` 打包与质量；
- `X-` 维护者接受的小默认；§10 是 v0.2 backlog。
- **版本术语：** v1 ≡ v0.1.0（首个公开发布）；文档里的“v1 范围”指 v0.1.0 的功能范围。
- **locked** 表示 v1 不再讨论；要改必须追加一条带日期的变更记录，并同步更新文档/图。
- **pending-spike** 表示方向已定、参数待 spike 验证；必须写明通过判据与失败后的产品形态。
- **deferred** 表示不在 v0.1.0 交付，进 v0.2 backlog。
- **superseded** 表示被新条目取代；保留原文与历史。

---

## 1. 产品与范围

### P-001 · 产品定位 — locked
Orbit Hub（环聚）是 Windows 11 上的**独立常驻托盘启动器**，不是 shell 替换、不是 PowerToys Run/Flow Launcher 插件，也不接管任务栏/开始菜单本身。它只接管用户指定的热键。

### P-002 · 受众与开源策略 — locked（2026-10-26 修订）
自用优先、开源（MIT）。**v0.1.0 发布前不接受外部 PR**；Issue 和设计反馈欢迎。之后是否接收贡献由维护者按轻量 CLA/DCO 决定，以便未来换协议。许可证不变。

> **2026-10-26 修订**：PR 闸门不再用版本号暗示；现行规则即本段（v0.1.0 前不收，之后由维护者定）。

### P-003 · 系统基线 — locked
Windows 11 **23H2+**，开发/验证基线 **24H2 / 25H2**，**x64**。不支持 Windows 10。arm64 暂不承诺，等有真机/需求再开。

### P-004 · 双主题身份 — locked（2026-10-26 修订）
**星环是第一眼**；List 是可选主题，不是默认主界面。裸 Win 打开主环，Win+S 打开 Search。`DECISIONS` 中“默认”只作为 List 主题的名字，不再表示默认启用。

> **2026-10-26 修订**：List 主题延后到 v0.2（见 U-005）；v0.1.0 只有星环。

### P-005 · v1 必须交付 — locked（2026-10-26 修订）
**v0.1.0 交付**：六胶囊 Ring（含子环、数字/方向/Enter/Esc）、搜索（Apps/Files/Websites/Web）、Everything(IPC)/Listary/Explorer、四终端胶囊、设置页（General / Files / Websites / Applications / Terminal / Search / HotKeys + Appearance 最小版 + About 最小版）、中英双语、便携模式、NSIS 安装包、JSON 配置、Shell 图标、`/favicon.ico` 简版、托盘/单实例/安全模式。

**v0.1.0 不交付（进 v0.2）**：List 主题、Appearance token 预览/自定义、favicon `<link rel=icon>` 解析、独立诊断页、条目拖拽排序、桌面模糊、全拼。

> **2026-10-26 修订**：原 2026-10-25 范围（六胶囊、Ring/List、搜索 Apps/Files/Websites/Web、Everything/Listary/Explorer、全量设置页、四终端胶囊、中英双语、便携模式、NSIS、JSON 配置、图标缓存、托盘/单实例/安全模式）收窄为先发 Ring 切片（DI-26）；A-006 的两套内置布局目标不变，只是时点后移。

### P-006 · v1 明确不做 — locked
Android、插件系统、AI/网页搜索、剪贴板历史、窗口切换、云同步、微软商店、自动更新、触摸手势、第三方布局主题代码、Windows Search、Steam/Epic 索引、拖拽到环、最近使用/搜索历史/pin。

### P-007 · Android — deferred
Android 版使用**不同技术栈、不同仓库**，本仓库不包含 Android 代码。等 Windows 版成熟后再讨论；技术栈和共享边界不在本清单内。

### P-008 · 命名与标签 — locked
产品名 `Orbit Hub`，中文副名`环聚`；可执行文件 `OrbitHub.exe`，identifier `com.orbithub.app`。六类胶囊默认英文标签（Files / Websites / Applications / Terminal / Search / Settings），用户可改名；改名后不随语言切换。

---

## 2. 平台与架构

### A-001 · Windows 技术栈 — superseded-by A-007（2026-12-16）
**Tauri 2 + React + TypeScript + Vite + Tailwind + Motion + Zustand + `tauri-specta`**；Rust 后端使用 `windows`、serde、tokio、notify、reqwest、tracing。Windows 与 Android 不共享 UI 技术栈。

### A-002 · 单进程、逻辑前后端分离 — locked
一个**非提权** Rust 进程。GPUI 视图只通过进程内类型化 Rust 命令和事件调用后端，不直接碰 Win32；不是本地 HTTP 服务、不是双进程。未来的“服务化”属于 v0.2+，v1 不做。

### A-003 · 双窗口 — locked（2026-10-26 修订）
`launcher`：透明、无边框、置顶、不占任务栏、不可缩放，光标处出现后固定。
`settings`：普通可缩放窗口、任务栏可见、记住尺寸，左侧固定侧边栏。

> **2026-10-26 修订**：launcher 尺寸 = 星环/子环/结果浮层最大边界 + margin；**不做全屏 overlay**。背景用 GPUI 半透明底盘，v0.1 不做桌面模糊；局部 Acrylic 留 v0.2 评估。

### A-004 · 开发环境 — locked（2026-11-22 修订）
**全部开发在 Linux**（编辑、编译、单元测试、交叉编译出 Windows exe）；Windows 24H2 只作**纯运行时/手测靶机，不需要装任何开发工具链**。交叉编译用 cargo-xwin（`x86_64-pc-windows-msvc`）或 CI `windows-latest` 出包；可选 Win11 VM 做日常迭代冒烟（结论只作参考）。**不能把 Linux/VM 上的构建当成 Windows 行为验证**——钩子/焦点/DPI/全屏/provider 等原生行为必须在 Win11 24H2 真机终验。

> **2026-11-22 修订**：维护者不在 Windows 上开发（Windows 无开发环境）。流程改为 Linux-only 编码 + 交叉编译/CI 出包 + Windows 仅运行手测。当前技术栈见 A-007。

### A-005 · 窗口与进程纪律 — locked（2026-10-26 修订）
launcher 关闭后焦点还给上一个窗口；不抢全屏独占应用的焦点；单实例（第二次启动唤起已有实例）；不创建第二个 app/本地服务器。配置、搜索、启动、图标全部在 Rust 侧收口。

> **2026-10-26 修订**：前台焦点获取失败时，重试一次（`AttachThreadInput`），仍失败则**不显示**窗口 + toast；禁止显示一个吃不掉键盘的 launcher。窗口 spike 退出项：钩子触发后 100/100 获得键盘焦点。

### A-006 · 渲染与主题边界 — locked（2026-10-26 修订）
v1 两套**内置布局**（Ring / List）+ **token 主题**（Rust 类型化主题值）。不做第三方布局代码、不做远程脚本、不做 eval。未来的 token 包必须是数据，不是代码。

> **2026-10-26 修订**：v0.1.0 只交付 Ring；List 随 v0.2 交付；两套内置布局的目标与边界不变。

### A-007 · Windows 技术栈 Rust + GPUI — locked（2026-12-16）

**维护者裁定**　采纳 Rust + GPUI，替代 A-001，结束 Phase 1b-0。应用为单一非提权 Rust 可执行文件，固定 `gpui = "=0.2.2"`。后台保留 `windows`、serde、tokio、notify、reqwest、tracing 和已有纯逻辑。视图通过类型化进程内接口访问后端。沿用 `gpui-window` 验证 1.1、1.2，停用 `tauri-window`。尚无产品脚手架或存量用户数据需要迁移。

**裁定依据**　Linux 交叉编译的程序已在 24H2 真机运行。普通窗口先后连续成功 116/116、100/100。[最新一轮](spikes/harness/gpui-window/README.md#game-handoff-2026-12-16)记录首帧回调 p50/p95 16.959/22.552 ms、空闲工作集 63.86 MiB。普通开始菜单组有 5 次放行记录，游戏切换仍发生 3 次焦点失败。

**保留验收项**　维护者同意将技术选型与剩余实机验收分开。1.1 跟踪全屏游戏转开始菜单和搜索、快捷键恢复、冲突与自愈。1.2 跟踪焦点归还和实际输入去向、透明区与窗外点击、窗口样式、DPI、多屏、设置窗口及性能复测。Q-009 的 P0/P1 门槛和 3/3/2 天时间盒保持不变。

**动机**：单语言（去掉 TS/React/Node 工具链）；从 Linux 干净交叉编译到 Windows（契合 A-004）；无 WebView2 子进程（Q-005 内存潜在利好，待实测）；GPU 自定义渲染契合星环动效；DirectWrite 原生 CJK/IME。

已知风险：GPUI pre-1.0 破坏性变更（需 pin revision）；Windows 是其最新后端，`PopUp` 窗在 Win 上仍带边框/阴影（Zed #14063），skip-taskbar/置顶/点击穿透需裸 Win32 外挂（gpui-kit PR #2964 / adabraka-gpui fork）；无平台 a11y（2026 Zed 读屏不可用）——v0.1 已不承诺读屏（U-014）故可接受，但 v0.2 List+读屏逃生舱须重审。

**通过判据（栈决策 spike，Win11 24H2 真机，可观测）**：
1. 构建：GPUI 应用能从 Linux 交叉编译到 `x86_64-pc-windows-msvc`（cargo-xwin）或在 CI `windows-latest` 构建，产出可运行 exe。
2. 窗口：透明 + 无边框 + 环大小 + 置顶 + 不占任务栏窗口，在光标所在监视器、光标处出现；每监视器 DPI 正确；工作区 clamp（A-003/U-004）。
3. 点击：窗口内透明区点击关闭并吞掉；窗口外点击穿透并关闭（T-004/U-010）。
4. 焦点：全局热键触发后 100/100 获得键盘焦点（失败重试一次 `AttachThreadInput`，仍失败不显示 + toast）；关闭后焦点归还上一个窗口（A-005）。
5. 触发/托盘：裸 Win/Win+S 经 `platform-logic` 分类器触发；托盘图标 + “显示启动器”可用；Alt+Space 兜底。
6. 性能：按 `docs/TESTING.md` §6 量空闲内存 + 热键到可见（去掉 WebView2 后重定 Q-005 基线）。

**评估记录**　以下保留约两天的选型过程和历次构建结果。各条状态仅对应当时的探针，最终裁定见本节开头。

> **2026-11-22 构建探针（判据 1 证据）**：在本 Linux 开发机用 cargo-xwin 把 `gpui` 0.2.2（`default-features = false, features = ["windows-manifest"]`）交叉编译并链接成 Windows `PE32+ x86-64` exe（最小探针；工具链在 gitignored `.xwin/`，Windows SDK + gpui 依赖树已缓存）。**判据 1“能交叉编译出 exe”已获证**；判据 2–6（环窗口语义/点击/焦点/触发托盘/性能）仍须 Win11 24H2 真机验证，由 `spikes/harness/gpui-window/` 承载。本探针不宣布 spike 通过，当时仍沿用 A-001。

> **2026-12-16 · Windows 11 24H2 [手测记录](spikes/harness/gpui-window/README.md#windows-11-24h2-smoke-test-2026-12-16)**：维护者运行 `gpui-window.exe` 未察觉异常，判据 1 通过。日志记录 26 次显示、26 次关闭，其中 4 次关闭后未能确认焦点归还。判据 2–6 仍需补验，优先复测焦点归还与连续 100 次热键获取焦点。当时继续验证。

> **2026-12-16 · 同日[热键复测](spikes/harness/gpui-window/README.md#windows-11-24h2-hotkey-run-2026-12-16)**：24H2 构建 `842ae763530d` 观察到热键焦点获取 105/124，最长连续 55 次，判据 4 未达标。关闭后 105 次确认归还，另 3 次因点外或失焦跳过。维护者回忆失败与开始菜单已展开有关，原日志不能确认原因。最近 100 个有效热键首帧回调 p50/p95 为 14.623/19.749 ms，未采得空闲 RSS。修订探针后定向复测，当时尚未选型。

> **2026-12-16 · [24H2 定向复测](spikes/harness/gpui-window/README.md#windows-11-24h2-retest-2026-12-16)**：构建 `a6d06b035784` 获取焦点 99/104，最长连续 96 次。5 次失败均记录 attach 错误 5，未记录开始菜单匹配。89 次确认归还，10 次主动跳过。首帧回调 p50/p95 为 16.981/25.379 ms，空闲工作集中位数 70.01 MiB。判据 4 未达标，继续分场景验证。

> **2026-12-16 · [分场景验证](spikes/harness/gpui-window/README.md#windows-11-24h2-split-runs-2026-12-16)**：构建 `0d527a25d948` 普通窗口热键 116/116，最近 100 帧 p50/p95 15.459/20.061 ms，空闲工作集 63.14 MiB。原生开始菜单组热键 3/12，失败 9 次均记录 attach 错误 5。维护者确认菜单未收起、环未显示、有系统提示。Alt+Space、托盘各成功一次。普通窗口连续计数达标，开始菜单场景未解决。

> **2026-12-16 · 开始菜单独立检测**：构建 `4ed7d4d8f803` 的 12 次热键中，9 次系统报告开始菜单可见且前台为 SearchHost，定向 Esc 均投递成功，但均未收起菜单，焦点重试报错 5。另 3 次前台为 Other，获取焦点后失活。按维护者要求改用下述 T-001、T-004 路由。既有失败记录保留，后续结果见本节裁定依据。

---

## 3. 触发与安全

### T-001 · 默认热键 — locked（2026-10-26 修订）
- **裸 Win 单击** → 主环（加速入口，可降级）；
- **Win+S** → Search（加速入口，可降级）；
- **Alt+Space** → 主环兜底（best-effort；失败时引导改键，托盘始终可用）；
- 两个 Win 触发器**独立开关**，默认开；关掉就不装对应钩子。

> **2026-10-26 修订**：裸 Win / Win+S 不再承诺“必须 100% 可用”，改为可观测、可降级的加速入口。Alt+Space 注册失败 → 设置页 inline 报错 + 托盘 toast + 候选组合建议，**不静默改绑**。托盘“显示启动器”是最终保底入口。钩子失效时自动降级到组合键并提示，不锁死。

> **2026-12-16 补充**：原生开始菜单可见时，裸 Win 和 Win+S 整次按键交给 Windows。不屏蔽 Start，不发送 Esc，不尝试抢焦点。菜单关闭后从下一次按键自动恢复，遵守用户暂停和安全模式。默认绑定不变。预期放行单独验收，不计入唤起次数。普通场景漏触发仍算失败。

### T-002 · HotKeys 页 — locked（2026-10-26 修订）
全局热键全部在 OrbitHub Settings → HotKeys 统一管理。动作：打开主环 / 打开 Search / 切换 Ring-List / 打开 OrbitHub Settings / 暂停恢复 Win 接管。每个动作最多一个普通组合（`RegisterHotKey`），可为 `null`；**系统触发器只有 Win 单击、Win+S**，可关不可改成别的裸键。冲突检测 + 重置默认。环内 1–6/方向/Enter/Esc 固定，不在此页。

> **2026-10-26 修订**：修正“每个动作一个普通组合”的绝对说法；Open Search 的普通组合默认 `null`（Win+S 是系统触发器），其余动作按 DATA-MODEL 的默认值。

### T-003 · 钩子安全 — locked（2026-10-26 修订）
钩子独立线程，回调只入队，不做 UI/IO/磁盘/网络。启动写 `session.lock`；异常退出后本次启动**自动停用 Win 接管**，托盘 toast + “重新启用/查看日志”；启动按住 Esc 跳过接管；连续两次异常保持停用，直到手动开。

> **2026-10-26 修订**：加钩子自愈——每 60s 从钩子线程重装一次，并在解锁/显示/睡眠恢复时重装；重装失败写日志 + 托盘状态。关机/注销/更新重启走 `WM_QUERYENDSESSION`/`WM_ENDSESSION`，写 clean-exit 标记后再删 lock。`session.lock` 记 PID + sessionId + bootTime；异常判定 = lock 存在且无 clean-exit。连续两次异常保持停用不变。

### T-004 · 全屏与焦点 — locked（2026-10-26 修订）
全屏独占应用前台时默认不弹（可配白名单）；关闭/失焦/Esc/点环外关闭；**窗口内透明区域的点击关闭并吞掉；窗口外点击穿透并关闭**；v1 不做逐像素穿透；关闭后焦点还给上一个窗口。焦点获取失败时重试一次，仍失败不显示 + toast（见 A-005）。

> **2026-10-26 修订**：原“点环外吞掉这次点击”只在窗口内成立；窗口外无法吞掉，改为穿透。吞掉窗口外点击需要第二个全局钩子，v1 不做（见 U-010）。

> **2026-12-16 补充**：可选游戏模式开启后，前台全屏游戏期间暂停所有唤起快捷键，包括 Win、Win+S 和 Alt+Space。支持系统自动检测及用户添加的游戏程序。从游戏打开原生开始菜单或搜索时继续放行，返回全屏游戏时保持禁用。窗口化、退出或切换至普通程序后重新判断并恢复原策略，不静默改键。保留托盘与已有独占全屏保护。1b 探针使用会话内开关和 EXE 列表，不引入配置文件或迁移。

### T-005 · 提权模型 — locked
启动器自身永远非提权。管理员项每次走 `ShellExecuteEx` `runas`，**不做计划任务/服务静默提权**；UAC 关闭时可自然不弹，但代码路径按 UAC 开启设计。

### T-006 · 已知限制 — locked
Win+L、Ctrl+Alt+Del、UAC 安全桌面不可接管；游戏反作弊、提权窗口前台、远程桌面、IME 切换是边缘案例。文档记录，不承诺全兼容。裸 Win 只做“轻量路由 + 未分配 VK 屏蔽 Start”，不吞掉所有 Win 组合再回放。

### T-007 · 托盘 — locked
原四项菜单已由文末 2026-12-22 修订为五项。原定菜单为显示启动器 / OrbitHub 设置 / 暂停-恢复 Win 接管 / 退出。主题、语言、自启不在托盘重复。

---

## 4. 交互与视觉

### U-001 · 六胶囊 — locked
Files / Websites / Applications / Terminal / Search / Settings。**名称、图标可改；顺序、数量锁死**。schema 仍按数组渲染，为 v0.2 顶层自定义留缝。Settings 是二级星环，不是直接动作。

### U-002 · Settings 子环 — locked
两个固定系统项：**WinSys Settings**（`ms-settings:`）和 **OrbitHub Settings**（打开设置窗口）。系统项固定，不进入条目编辑器。

### U-003 · 星环交互 — locked
主环**静态六格**；hover 只高亮，单击进入子环/执行叶子；数字键 1–6 直达；子环 >8 项才启用滚轮旋转；Backspace/Esc/右键返回；Esc/点外部关闭；打字即搜。**拖拽甩出 v0.2**。

### U-004 · 出现位置 — locked
以**光标为圆心**出现，之后固定；按光标所在显示器取 DPI；用工作区 clamp；超出边界整体平移，仍放不下缩到 0.85；原地 scale/fade；关闭后焦点归还。

### U-005 · List 主题 — deferred（2026-10-26）
搜索优先 + 空状态六类 chips（Files / Websites / Applications / Terminal / Search / Settings）。点 chip 展示该类条目列表；Search chip 聚焦输入；Settings chip 显示两个系统项。与 Ring 共用同一状态机/搜索/排序。

> **2026-10-26 修订**：v0.1.0 不交付 List 主题；随 v0.2 一起交付（含读屏逃生舱）。A-006 的两套内置布局目标不变。

### U-006 · 搜索浮层 — locked
选中 Search 后，单输入胶囊展开成搜索栏，六胶囊淡出，结果是**列表浮层**（复用 List 组件），分组 **Apps / Files / Websites / Web**。上限 **8 / 8 / 4 / 1**；精确 > 前缀 > 模糊；策展优先于索引。

### U-007 · 搜索动作 — locked（2026-10-26 修订）
Enter 打开；Shift+Enter 所在文件夹（文件/文件夹/应用）；Ctrl+Enter 管理员启动（应用/终端）；**Ctrl+Shift+C 复制路径/URL（Ctrl+C 保留输入框原生复制）**；右键同动作。**v1 无最近使用、搜索历史、pin**；空查询显示六 chips，不显示历史。

> **2026-10-26 修订**：原 Ctrl+C 与输入框原生复制冲突；结果路径复制改为 Ctrl+Shift+C，右键菜单保留。

### U-008 · Web 行为 — locked
URL 直接打开；否则 Web 行“用 Bing 搜索 …”，默认 Bing，可换 Google / DuckDuckGo / Baidu；默认浏览器。**不自动联网**，只有用户选择 Web 行才打开浏览器。

### U-009 · 动效 — locked

> 待机与悬停以文末 2026-12-19 修订为准。以下保留初版记录。

待机胶囊 1.0↔1.015 呼吸（6s，错峰 0.2s），环上一条高光 12s 缓慢绕行；hover 抬升 2px/1.06、图标增亮（140ms）；选中 pill 展开，环偏转 2–3°；子环 20ms stagger；开/关场 0.92→1 弹簧 + 模糊淡入；搜索时环收缩、输入条展开。`prefers-reduced-motion` 退化；隐藏暂停待机；不做持续 360° 旋转。

### U-010 · 背景 — locked（2026-10-26 修订）
不加全屏遮罩/桌面模糊，只给环局部阴影/光晕/GPUI 半透明底盘；不做逐像素穿透；**窗口内透明区点击关闭并吞掉，窗口外点击穿透并关闭**。

> **2026-10-26 修订**：窗口外点击无法在不加第二个全局钩子的前提下吞掉；v1 接受穿透。局部 Acrylic 模糊与“吞掉窗口外点击”都进 v0.2 评估。

### U-011 · 分类页编辑 — locked
Files / Websites / Applications / Terminal 页负责条目 CRUD、排序、图标、测试；空分类子环提示“去设置里添加”。v1 不做环上拖拽/内联编辑。

### U-012 · 设置页 IA — locked
侧边栏顺序：**General → Files → Websites → Applications → Terminal → Search → HotKeys → Appearance → 项目说明/About**。
- General：Capsules 六类名称/图标、自启、语言、启动行为、便携信息、更新检查（v0.2）。
- Search：provider 卡片/状态/Test/端口/引擎/条数/Explorer 提示与官方链接。
- Appearance：Ring/List（List 随 v0.2）、深浅色/跟随系统、强调色、token、reduced motion；v0.1.0 原定只保留深浅色/强调色/reduced motion。实验性开关见文末 2026-12-20 修订。
- About：版本、MIT、GitHub、第三方/致谢、日志/诊断、快捷键速查、灵感来源。

### U-013 · 双语 — locked
v1 简体中文 + English，设置页可切换；首次启动跟 Windows 显示语言（zh-* → 中文，其他 → English）；切换即时生效；两份 catalog 完整，缺失 key 回退英文。

### U-014 · 可访问性 — locked（2026-10-26 修订）
键盘全可达、焦点可见、Esc/Enter/方向键完整；reduced motion；高对比度 token；胶囊/结果 ARIA 标签；屏幕阅读器用户可切 List 主题作为逃生舱。

> **2026-10-26 修订**：读屏逃生舱随 List 在 v0.2 提供；v0.1.0 仍保证键盘可达、焦点可见、reduced motion、高对比度，但**不承诺读屏可用**，README/About 需写明。

---

## 5. 数据与配置

### D-001 · 配置位置 — locked
默认配置 `%APPDATA%\OrbitHub\config.json`；缓存/日志/图标 `%LOCALAPPDATA%\OrbitHub`。便携 ZIP 检测 `portable.txt`，使用 `.\data\config`、`.\data\cache`、`.\data\logs`，不写注册表（自启默认关）。`--data-dir` 留给测试/高级用户。

### D-002 · 顶层模型 — locked（2026-10-26 修订）
JSON 顶层：`schemaVersion`、`settings`、`categories[6]`。六类固定 id：`files`、`websites`、`applications`、`terminal`、`search`、`settings`；`system: true`。Settings 的两个系统项固定；Search 是系统输入，不是普通条目。

> **2026-10-26 修订**：`categories[].name` 可为 `null`（= 当前语言的默认名）；字符串 = 用户改名，不随语言切换。分类与条目的图标统一为对象形式（见 D-006）。

### D-003 · Item 类型 — locked（2026-10-26 修订）
`type = folder | url | app | command | system`。v1 设置页只编辑六类里的**叶子条目**；`group` 类型在 schema 中保留给 v0.2 的嵌套组，v1 不暴露创建入口。

> **2026-10-26 修订**：配置里出现 `group`：保留原样、不渲染、给警告；出现 `system`：丢弃 + 警告（系统项由后端注入）；未知字段 round-trip 保留（避免 GUI 保存丢数据）。

### D-004 · 配置生命周期 — locked（2026-10-26 修订）
`schemaVersion` + 迁移；原子写（temp + rename）；迁移前备份；热重载；导入/导出；手改 JSON 与 GUI 双轨；校验失败保留上一份 good config，不白屏。

> **2026-10-26 修订**：写入后记录 path+mtime+size+hash（500ms 宽限）忽略自身回声；磁盘文件无效时先另存 `config.invalid-<ts>.json` 再保存；last good 固定 `backups/last-good.json`；导入合并时冲突 UUID 重新生成；设置页无未保存修改时自动重载，有修改时显示“重新加载/覆盖保存”横幅。

### D-005 · 校验 — locked（2026-10-26 修订）
路径存在性：**保存时警告、不阻断；启动时确认**（缺失 = 启动失败 toast + 定位；网络盘/移动盘/未挂载 VHD 不视为校验错误）。URL 仅 **http/https**；名称非空；重复目标警告不阻断；导入做 schema 校验；错误定位到字段/行。自定义命令/终端项允许可执行路径与参数；**用户输入永不插值进命令行，args 数组按 `CommandLineToArgvW` 规则转义，cmd.exe 元字符单独处理**。

> **2026-10-26 修订**：删除“路径必须存在”的硬校验（与离线盘冲突）；“不拼 shell 字符串”改为可执行的转义规则 + 单测。

### D-006 · 图标 — locked（2026-10-26 修订）
应用/文件夹用 `IShellItemImageFactory`（256px）→ `SHGetFileInfo` 兜底；网页默认抓 `<origin>/favicon.ico`（3s 超时、跟随重定向、直连、不走第三方服务，可关闭），失败退字母头像；分类用 Lucide 精选集 + 自定义 PNG/SVG；自定义图标复制到 `%APPDATA%\OrbitHub\icons`；缓存 `%LOCALAPPDATA%\OrbitHub\icons`；懒加载。

> **2026-10-26 修订**：v0.1 只做 `/favicon.ico`；`<link rel=icon>` 解析、大小上限、`apple-touch-icon` 进 v0.2（DI-24）。图标引用统一为对象形式，分类与条目同一套。

### D-007 · 本地数据边界 — locked
配置、图标、日志都是本地文件；无数据库；无遥测；无崩溃上传。日志滚动 7 天/10MB。

---

## 6. 搜索与启动

### S-001 · 应用索引 — locked
开始菜单（用户 + 全局）`.lnk` + UWP `AppsFolder`（AUMID）+ 注册表 `App Paths`。启动全量扫；`notify` 监听开始菜单，2s 防抖增量重扫；UWP/App Paths 启动扫 + 手动“刷新应用索引”。按解析目标/AUMID 去重，用户开始菜单优先；名字含 uninstall/卸载 默认不进索引（可配置）。索引只在内存，图标懒加载。

### S-002 · 文件 provider 优先级 — locked（2026-10-26 修订）
**Everything → Listary → Explorer**，固定优先级；用户只能启用/禁用，不能拖拽排序。**不自动启动第三方应用**；只提供“启动 Everything”按钮。

> **2026-10-26 修订**：删除 `search.provider` 手选项（`auto|everything|listary|explorer`）；Explorer 是显式动作，不是结果源，不进枚举。

### S-003 · 接入方式 — locked（2026-10-26 修订）
**Everything 只走 IPC**；v1 不做 HTTP Server 兜底，也不引导用户开启（HTTP Server 会把文件系统暴露到局域网）。引导用户安装 Everything Service 并以非提权运行。Listary 走本地 HTTP（默认端口 38431，需用户手动开启 API）；Explorer 用 `search-ms:query=<q>&crumb=location:shell%3A%2F%2FMyComputer`（This PC）兜底。**v1 不实现 Windows Search/SystemIndex**。

> **2026-10-26 修订**：原“优先 IPC（失败走 HTTP）”取消。Everything IPC 是 `WM_COPYDATA` 打到其隐藏窗口，非提权客户端访问提权运行的 Everything 会被 UIPI 挡掉——正确做法是让 Everything 非提权运行 + 装 Service，而不是开 HTTP。

### S-004 · Provider 诊断 — locked（2026-10-26 修订）
Search 设置页 provider 卡片显示 **Connected / Not running / API disabled / IPC denied**，带 Test 按钮、Listary 端口、开启说明。无 provider 时 Files 组提示“安装 Everything 获得即时文件搜索”+ 官方链接；已安装任意一个则不提示。Everything 管理员运行导致 IPC 受限时，提示“安装 Everything Service 并以普通权限运行”，**不引导开 HTTP**。

> **2026-10-26 修订**：状态不再只在启动/设置页/Test 时更新；每次文件查询实时探测（Everything `FindWindow`，Listary TCP 100ms），正缓存 30s / 负缓存 5s，连续失败退避 30s，状态变化发事件。

### S-005 · 搜索管线 — locked
本地条目/应用 120ms 防抖，文件 250ms；请求可取消；结果分组与上限见 U-006；文件结果带 provider 徽标；不合并多 provider 结果。

### S-006 · 启动语义 — locked（2026-10-26 修订）
应用：`.lnk` / `.exe` / UWP AUMID；支持 args/cwd/管理员。文件夹：Explorer 打开。网页：默认浏览器。终端：cmd / PowerShell 5.1 / cmd(admin) / PowerShell(admin)；优先 `wt.exe`，没装 Terminal 用 conhost；cwd 默认 `%USERPROFILE%`；PowerShell 7 作为自定义项，不做默认第五项。

> **2026-10-26 修订**：提权后的 cwd 传递方式由 spike 验证（wt `-d` / cmd `cd /d` / pwsh `Set-Location`）；若不可靠，写成已知限制。启动一律经 `CommandLineBuilder`，不拼字符串。

### S-007 · 管理员启动 — locked（2026-10-26 修订）
每个管理员项单独 UAC；`runas` 失败退 conhost 并 toast；启动器自身非提权。UAC 关闭时不弹，不改变代码路径。

> **2026-10-26 修订**：区分用户取消 UAC（`ERROR_CANCELLED` = 静默放弃，不降级、不 toast）与真正失败；只有 wt.exe 缺失或 ShellExecuteEx 真失败才退 conhost。

### S-008 · 文件结果动作 — locked（2026-10-26 修订）
Enter 打开；Shift+Enter 所在文件夹；**Ctrl+Shift+C 复制路径（Ctrl+C 原生）**；右键同动作；不做 pin/最近使用。

> **2026-10-26 修订**：与 U-007 同步，结果路径复制改为 Ctrl+Shift+C。

---

## 7. 设置与本地化

### G-001 · 唯一设置入口 — locked
OrbitHub Settings 是唯一设置入口；托盘菜单按 T-007 最新修订执行。所有自定义（六类名称/图标、条目、热键、主题、语言、provider、终端）都在设置页完成。

### G-002 · 条目编辑器 — locked
按类型给字段：folder 路径；url URL + favicon/手动图标；app 目标 + args + cwd + 管理员；command shell + args + cwd + 管理员；system 固定动作。带测试按钮、校验、重复警告。v1 不做拖拽/内联编辑。

### G-003 · 双语实现 — locked
所有用户可见文案走 i18n JSON（`zh-CN` / `en-US`）；六类默认英文标签；设置页/提示/错误全本地化；英文文案 AI 初稿 + 维护者审校。

### G-004 · 主题 token — locked
v1 内置 Dark / Light / System + 强调色；token 覆盖颜色、圆角、阴影、字体、图标风格、动效强度；不安装第三方 token 包（v0.2）。

### G-005 · 诊断页 — locked（2026-10-26 修订）
About/Diagnostics：版本、构建、provider 状态、日志目录、复制诊断、第三方 notices、快捷键速查。无遥测/上传。

> **2026-10-26 修订**：v0.1.0 把诊断信息合并进 About 最小版；独立诊断页随 v0.2。

---

## 8. 打包与质量

### Q-001 · 安装包 — locked
**NSIS per-user + 便携 ZIP**，不做 MSI；安装到 `%LOCALAPPDATA%\Programs\OrbitHub`；自启写 HKCU；卸载默认保留 `%APPDATA%\OrbitHub` 配置。

### Q-002 · 签名与更新 — locked
v1 **不签名**，发布 SHA256 + SmartScreen 说明；自动更新 **v0.2**（GitHub Releases，更新组件另选，更新清单单独签名）；v0.1 手动下载。

### Q-003 · CI/发布 — locked
GitHub Actions `windows-latest` 使用 Rust stable 和缓存，检查格式、Clippy、Rust 单测，`cargo build --release` 后用 NSIS（`makensis`）打包并生成便携 ZIP。tag `v*` 生成 draft release，附 SHA256 + CHANGELOG。沿用 SemVer、Keep a Changelog 与主干开发。

### Q-004 · 测试 — locked
Rust 单测（配置/索引/ranking/provider 解析/视图状态/i18n）+ 手动 Windows smoke；v1 不做 Playwright E2E。钩子/窗口/提权/IME/多屏必须 Windows 手测。

### Q-005 · 性能预算 — locked（2026-10-26 修订）
冷启动 <2s；热键到可见 <100ms；空闲内存 <150MB；应用搜索 <30ms；文件首屏 <300ms（Everything 热）；安装包 <30MB。

> **2026-10-26 修订**：预算是**软目标 + 触发线**，不是发布硬门槛。先量；超 150MB 就改本条目并记录理由；实测 >250MB 或冷启动 >3s 时强制评估换栈/砍功能。测量口径见 `docs/TESTING.md` §6（GPUI 单进程工作集、首帧回调 p50/p95）。

> **2026-12-16 基线**　24H2 探针数据见 A-007。采样值在软目标内，正式应用仍须按 §6 复测，预算和触发线保持不变。

### Q-006 · 日志 — locked
`%LOCALAPPDATA%\OrbitHub\logs`，滚动 7 天/10MB；无遥测、无崩溃上传；诊断页可复制。

### Q-007 · 许可证/贡献 — locked（2026-10-26 修订）
MIT；v0.1.0 前不收外部 PR；LICENSE 第一天放；README 中英双语；第三方 notices 在 About。

> **2026-10-26 修订**：与 P-002 对齐，PR 闸门写死为 v0.1.0，不再用“v1”代指。

### Q-008 · 文档 — locked（2026-11-22 修订）
`AGENTS.md`（Windows 大小写不敏感）、`README.md` / `README.zh.md`、`DECISIONS.md`、`docs/`、`docx/`（导出文档）；两张交互图与图源同放 `docs/diagrams/`，不要手改 HTML。

> **2026-11-22 修订**：两张生成图 HTML 从根目录移入 `docs/diagrams/`（与 JSON 图源同目录），根目录更精简、为 Phase 2 脚手架腾位；图内容不变，仅 relocation。同步更新全部链接、`.gitattributes`、JSON `meta.output`、`docs/diagrams/README.md`。`docx/` 占位目录保留。

### Q-009 · 决策状态与 spike 治理 — locked（2026-10-26）
- 决策状态：`locked` / `pending-spike` / `deferred` / `superseded`。
- `pending-spike` 只授予被 spike 直接影响的条目；每条必须写通过判据 + 失败后的产品形态，否则不得进入该状态。
- 子项级的待验证参数不放宽整条状态；在条目的修订说明里写判据与失败形态即可（例：S-006 的提权 cwd 传递）。
- Phase 1 三个 spike 时间盒 3/3/2 个工作日；每天一页 log（结论 + 录屏）。
- P0/P1 必须在脚手架前结案（改决策/改文档/降级为 P2 并写理由）；P2 可带明确 defer 进 Phase 2。
- spike 由维护者按可观测判据宣布通过；不设第三方评审。

> **2026-11-22 执行细化**：Phase 1 拆为 1a（Linux 准备：`spikes/` 工作区平台无关纯逻辑 + hermetic 单测，无硬时间盒）→ 1b（Win11 24H2 真机执行 1.1–1.3，3/3/2 工作日时间盒）。这是执行顺序细化，**不放宽**本条门槛：P0/P1 仍须在脚手架前结案，应用脚手架仍等 1b；1a 不搭脚手架。core 纯逻辑在 1b 结案后提升进 Rust 应用的 `src/`。

---

## 9. 维护者接受的小默认

这些没有单独投票，但已包含在共识里；如要改，按 X 条目记录。

- **X-001** x64 首发；arm64 暂不承诺。
- **X-002** 安装器最低 Win11 23H2；主测 24H2/25H2。
- **X-003** 启动默认只驻留托盘；第二次启动唤起主环；`--settings` 打开设置；开启 Win 接管时建议自启，但自启仍可选。
- **X-004** URL 仅 http/https；其他 scheme 进 v0.2。
- **X-005** 空搜索显示六 chips，不显示历史；不自动联网。
- **X-006** v1 内置 Dark/Light/System + 强调色；不装第三方 token 包。
- **X-007** 中文输入法组合期间不触发搜索/回车；Enter 只确认候选。
- **X-008** HotKeys 页只管全局热键；环内 1–6/方向/Enter/Esc 固定。
- **X-009** 应用索引排除 uninstall/卸载（可配）；Steam/Epic 不做。
- **X-010** 当前仓库文档中文优先；公开前补英文。
- **X-011** Search 已打开时再按 Win+S = 聚焦输入，不关闭；Search 中按 Win 回主环（再按关闭）；Search 中 Esc 空查询回主环。
- **X-012** 拼音只做首字母（最低匹配层）进 v0.1；全拼进 v0.2。
- **X-013** 单实例按用户会话全局，不按数据目录；第二个实例转发后退出。

---

## 10. v0.2 backlog（明确不在 v0.1.0）

- List 主题（chips/搜索优先布局，含读屏逃生舱）。
- 局部 Acrylic 模糊（先验证与 `transparent: true` 共存）。
- favicon `<link rel="icon">` 解析、响应大小上限、apple-touch-icon。
- 条目拖拽排序（v0.1 用上/下移按钮）。
- 全拼（首字母已在 v0.1）。
- 自动更新 + 更新签名密钥。
- Windows Search / SystemIndex provider（优先 C# sidecar，避免 Rust COM/OLE DB）。
- 拖拽文件夹/URL 到环上快速添加。
- 最近使用、搜索历史、从结果 pin 到分类。
- Steam / Epic 库索引。
- 用户可安装 token 主题包（只能改 token，不能执行代码）。
- 每项指定浏览器 / 替代文件管理器。
- 顶层胶囊自定义（增删/排序）。
- 嵌套 group 的设置页编辑。
- Everything HTTP 兜底（仅当 IPC 不可用且能安全绑定 127.0.0.1 时评估）。
- 窗口外点击吞掉（若鼠标钩子成本可接受）。
- Playwright E2E。
- arm64 构建与真机验证。
- 触摸/平板手势（与 Android 无关）。

---

## 11. 变更记录

| 日期 | 变更 | 原因 |
|---|---|---|
| 2026-10-25 | v1 决策首次锁定（P/A/T/U/D/S/G/Q/X） | 设计 grill 收敛；两张图通过 showcase 校验 |
| 2026-10-25 | 补充 X-011：Search 内 Win+S 聚焦、Win 回主环 | 状态机补 subring→Search；消除“按实现定”的歧义 |
| 2026-10-26 | 设计审查 27 条结案；新增 Q-009/X-012/X-013；修订 P-002/P-004/P-005/T-001..T-004/A-003/A-005/A-006/U-005/U-007/U-010/U-012/U-014/D-002..D-006/S-002..S-004/S-006..S-008/G-005/Q-005/Q-007 | 与维护者逐条 grill；逐条去向见 `docs/DEVELOPMENT-ISSUES.md` |
| 2026-10-26 | v1 ≡ v0.1.0；PR 闸门写死为 v0.1.0 | DI-08：消除 v1/v0.1/v0.2 混用 |
| 2026-10-26 | v0.1.0 收窄为 Ring 切片；List 主题、模糊、拖拽、favicon link 解析进 v0.2 | DI-26：缩小首版，先验证星环手感 |
| 2026-10-26 | 窗口环大小、窗口内吞/窗口外穿透、焦点失败不显示、无桌面模糊 | DI-01/02/03；取消 Acrylic 计划 |
| 2026-10-26 | 钩子自愈 + 关机 clean-exit + lock 身份 | DI-03/04：静默脱钩与误判崩溃 |
| 2026-10-26 | Everything 只走 IPC；数据模型收敛（origin/source、name null、图标对象、校验规则） | DI-05/09..14：安全与 schema 一致性 |
| 2026-10-26 | 性能预算改为软目标 + 触发线 | N1：WebView2 内存没有余量，先量后定 |
| 2026-11-22 | Q-008 修订：两张生成图 HTML 移入 `docs/diagrams/`（内容不变）；`docx/` 保留 | 仓库整理：根目录精简、图源与产物同目录，为 Phase 2 脚手架腾位 |
| 2026-11-22 | Q-009 执行细化：Phase 1 拆 1a（Linux `spikes/` 纯逻辑+单测）→ 1b（Win11 真机 3/3/2 天）；门槛/时间盒不变 | 开发机当前在 Linux，先做可本机验证的纯逻辑，降低真机时间盒风险 |
| 2026-11-22 | A-004 修订：Linux-only 开发 + 交叉编译/CI 出包 + Windows 仅运行手测（无开发工具链） | 维护者不在 Windows 开发；Windows 无开发环境 |
| 2026-11-22 | 新增 A-007（pending-spike）：GPUI 全 Rust 前端栈候选 + 栈决策 spike 判据/失败形态；A-001 暂不变 | 维护者提议 Rust+GPUI；单语言+Linux 交叉编译+无 WebView2，须真机 spike 验证环窗口/焦点后再定 |
| 2026-12-16 | T-001、T-004 补充开始菜单放行与可选游戏模式 | 原生菜单未能收起，维护者选择将快捷键还给系统，并要求全屏游戏免打扰。默认键位、A-001 和 A-007 门槛不变 |
| 2026-12-16 | 维护者锁定 A-007，替代 A-001，同步 A-002/003/006、Q-002 至 Q-005、Q-009 与 T-004 | 24H2 普通窗口连续 100/100，选定 Rust + GPUI 单进程。游戏与系统菜单交接留在 1.1，窗口缺项留在 1.2。保留原生后端，无产品数据迁移 |

**改决策的流程：**

1. 在 `DECISIONS.md` 追加一条 dated entry（新 ID 或修订说明）。
2. 写清影响面：文档、图、配置迁移、测试、发布。
3. 更新 `docs/` 对应文档；如涉及架构/状态，重跑 `docs/diagrams/` 的 JSON。
4. 不要删除旧决策；标记 superseded，保留历史。

### 2026-12-18 · Q-009 执行记录 · Phase 1b 结案

维护者确认 Explorer 定向复测只打开一次且显示结果，指示进入 Phase 2。1.1 钩子与恢复、1.2 窗口、1.3 文件服务与图标分别按[验收与交接记录](docs/PHASE-1-CLOSEOUT.md)结案。采用现有 Rust + GPUI 路径，剩余验证按表中理由、失败处理及复测点逐项转 P2。无待决 P0/P1 阻止脚手架。S-003 首次请求不变，仅在路径错误 3 时以同范围的 Shell 已知文件夹名重试一次。保留 v0.1 范围、原生验收和发布矩阵，不变更 schema，无用户数据迁移。

### 2026-12-19 · U-009 修订 · Phase 3A 胶囊动效

维护者根据首轮录屏确认取消待机呼吸和悬停抬升、缩放，避免胶囊与文字抖动。主环胶囊保持定宽、定中心，悬停时仍在 140 ms 内增亮并展开第二行。移开时胶囊和短弧经过中亮再淡出。12 s 高光沿主轨内侧绕行，经过的胶囊只亮到中亮，不触发选择。减少动态效果、隐藏暂停和其他 U-009 约定不变。仅影响 v0.1 视觉，无配置迁移或发布范围变化。按 [Phase 3A 复测清单](docs/PHASE-3A-SMOKE.md)检查。

### 2026-12-20 · U-012 修订 · 实验性胶囊材质

维护者完成新版验证后确认，将已有的液态玻璃实验移到外观页强调色下方，允许随时切换并记住选择。新增“实验性功能 → 启用液态玻璃效果”。开启后六个主环胶囊使用固定中性材质，其他区域继续应用明暗模式和强调色。遵守 U-010，不采样或模糊桌面。

配置沿用 schemaVersion 1，新增可选布尔值 `settings.theme.liquidGlass`，缺省关闭，无需迁移。页面路由、进程结构、两张图的节点与转移及发布范围不变。按 [3C 手测清单](docs/PHASE-3C-SMOKE.md)复测切换、重启、动效与焦点。

### 2026-12-21 · U-009、U-012、G-004 补充 · 胶囊文字与壁纸取色

维护者复测发现中英文长标签显示不全。保留主副环的固定宽度与位置，停留或键盘选中时仅滚动超宽文字，减少动态效果时改用静态提示。设置沿用现有侧栏顺序，按 WinUI 3 风格调整。玻璃实验继续使用主环中性材质，边缘按胶囊半径折射内置光影，不采样桌面。

按维护者本轮要求，将路线图中原暂缓的莫奈取色作为内置强调色选项纳入本轮。仅选择 `settings.theme.accent` 为 `monet` 时读取本地壁纸，失败临时回退蓝色。六种预设、默认值和 schemaVersion 1 不变，旧配置无需迁移。回退旧程序前先选固定预设。进程、页面及状态图不变。按 [3C 手测清单](docs/PHASE-3C-SMOKE.md)复测。

### 2026-12-22 · U-012 修订与 T-004 落地

维护者确认修订 12 月 20 日的实验范围。为消除换环时的材质跳变，主环与副环胶囊共用中性折射材质，玻璃层不透明度至少减半，前景文字与图标单独绘制。沿用原开关，不采样桌面。莫奈取色可读取正在运行的 Wallpaper Engine 的本地壁纸预览。

正式版在快捷键页保存游戏模式和自选游戏路径。schemaVersion 1 新增可选的 `settings.takeover.gameMode` 和 `gameExecutables`，旧配置缺省关闭、列表为空，无需迁移。托盘菜单、进程结构、页面与状态图转移不变。按 3C 与 3D 清单复测。

### 2026-12-22 · T-007、G-001 修订 · 托盘游戏模式

维护者确认，为方便进出游戏时快速切换，托盘菜单扩展为五项。在暂停或恢复 Win 接管与退出之间增加游戏模式，勾选表示已经启用。开关与快捷键页共用 `settings.takeover.gameMode`，保存后生效。游戏列表只在设置页管理。无需迁移，进程、窗口和状态图不变。按 [Phase 4A](docs/PHASE-4A.md) 复测。
