# 路线图

> 决策以 [`../DECISIONS.md`](../DECISIONS.md) 为准。本文只排顺序和验收，不改范围。

## 总览

| 阶段 | 目标 | 状态 |
|---|---|---|
| Phase 0 | 产品/架构/交互设计、决策清单、两张图 | ✅ 完成（2026-10-25）；审查修订（2026-10-26） |
| Phase 1 | 技术 spike：1a Linux 准备 → 1b-0 栈决策 → 1b 钩子、透明窗、provider 与图标 | [已结案并交接](PHASE-1-CLOSEOUT.md)（2026-12-18） |
| Phase 2 | Rust + GPUI 脚手架、CI、配置、i18n、托盘 | 补验中 |
| Phase 3 | v0.1 功能（六胶囊、搜索、设置、终端） | [3D 搜索与交付待实机验证](PHASE-3D-SMOKE.md) |
| Phase 4 | 加固、性能、安装包、手测矩阵 | 计划 |
| v0.2 | 自动更新、Windows Search、拖拽、recents/pin 等 | backlog |
| Android | 独立仓库/技术栈 | 未来 |

---

## Phase 1 — 技术 spike

以下保留原计划与判据。实测和延期项见[交接表](PHASE-1-CLOSEOUT.md)。

**Phase 1b 采用两轮 Windows 11 24H2 手测。** Linux 负责编码、自动测试与出包，Windows 只运行测试。按 [DEVELOPMENT §15](DEVELOPMENT.md#15-phase-1-检查清单) 执行。

| 轮次 | 一起验证 | 本轮产出 |
|---|---|---|
| 第一轮 | 1b-0 GPUI 与 1.1 钩子共测热键、焦点、点击和性能 | A-007 栈决策、钩子验证记录和缺项 |
| 第二轮 | 1.2 选定栈的窗口和 1.3 provider/图标共用设置窗口，补齐受影响或遗漏的用例 | 1.1–1.3 各自的结论与问题处理记录 |

1.1 游戏切换回归可与 1.2、1.3 并行。3/3/2 个工作日是各项时间盒，提前满足判据即可由维护者裁定结案。保留每日记录、录屏和维护者裁定。P0/P1 依 Q-009 结案后再搭脚手架。

### 1a. Linux spike 准备（已完成）

在 `spikes/` Cargo 工作区抽出平台无关纯逻辑 + hermetic Linux 单测，降低 1b 真机时间盒风险。这三个 crate 已于 Phase 2 迁入 `src/backend/`。

- `core/platform-logic/`：钩子按键分类状态机、`session.lock`/clean-exit/安全模式判定、`CommandLineBuilder`（argv 转义 + cmd 元字符）。
- `core/data-logic/`：配置类型/校验/迁移/round-trip（按 `DATA-MODEL.md`）、搜索排序/matchTier/去重/拼音首字母层（按 `SEARCH.md`）。
- `core/provider-logic/`：Everything IPC 报文封装、Listary 请求/响应类型 + URL、Explorer `search-ms:` URL、探测缓存/退避。传输走 trait + mock，测试不联网。
- `harness/{win-hook,tauri-window,provider-icon}/`：三个 1b spike 最小骨架 + README + log 模板。

约束：core crate 不依赖 Windows API；`cargo test` 在 Linux 全绿；hermetic；`thiserror`；不在用户/OS 输入上 `unwrap`；fmt/clippy 干净。1b 结案后把 core 纯逻辑提升进 `src/`（platform-logic→`platform/`+`state/`+`launch/`；data-logic→`config/`+`search/`；provider-logic→`search/providers`），harness 可丢弃。

**1a 退出：** 三个 core crate 单测覆盖判据并通过、fmt/clippy 干净、harness 骨架就位。完成 1a 不解除 1b 真机门槛。

### 1b-0. 栈决策（A-007，约 2 天，已结案）

2026-12-16 维护者选定 Rust + GPUI。24H2 普通窗口连续获取焦点 100/100。1.1 跟踪从全屏游戏进入系统开始菜单和搜索时的连续放行、返回游戏及切走恢复。1.2 沿用 `gpui-window`，继续验证焦点归还、点击、样式、多屏 DPI、设置窗口和性能。Q-009 仍适用。

### 1.1 Win 钩子（3 天）

- 裸 Win 单击 / Win+S；
- 组合键放行，不卡 Win；
- 未分配 VK 屏蔽 Start；
- IME、全屏、提权窗口、RDP、锁屏；
- `session.lock` + 安全模式 + Esc 跳过；
- 焦点获取 100/100（与窗口 spike 共测）；
- 关机/注销/重启后不进入安全模式；
- 60s 自愈重装；提权窗口前台 Start 是否闪现。

**退出：** 连续 100 次触发无卡键；常用 Win 组合正常；异常退出后下次启动停用接管；焦点 100/100；关机不误判；失败时能干净降级到组合键 + 托盘。

### 1.2 窗口（3 天）

> 采用 A-007 选定的 GPUI 窗口，沿用 1.1 的钩子和托盘。

- 透明/无边框/置顶/不占任务栏；
- 光标圆心 + 工作区 clamp；
- 多屏/每屏 DPI；
- 焦点归还；焦点失败不显示 + toast；
- 点击语义：窗口内吞、窗口外穿透；
- settings 普通窗口；
- 内存/显示延迟初测（GPUI 单进程工作集）。

**退出：** 1440p/4K、100/150/200% DPI 位置正确；无闪烁；焦点稳定；点击语义与文档一致；内存有可比较的数字。

### 1.3 Provider / 图标（2 天）

- Everything IPC（不做 HTTP）；
- Listary HTTP（38431）；
- Explorer `search-ms:`；
- provider 状态检测 + 探测缓存；
- Shell 图标（exe/lnk/UWP/folder）；
- favicon `/favicon.ico` / 字母头像 / 缓存。

**退出：** 成功/失败路径都能在设置页显示；图标无布局跳动；Everything 管理员运行时的 UIPI 失败能被识别。

---

## Phase 2 — 脚手架

已接入配置热重载、可配置快捷键与本地滚动日志。按[回传记录](PHASE-2-SMOKE.md)继续补验原生行为、性能及 Windows CI。

- Rust + GPUI 0.2.2；
- 进程内类型化 Rust 命令与事件；
- 配置读写/校验/迁移/热重载；
- i18n（zh-CN / en-US）；
- 主题 token + Ring 空壳（List 进 v0.2）；
- 托盘、单实例、`session.lock`、日志；
- GitHub Actions（Windows）+ 测试骨架。

**退出：** 空壳可启动；热键能显示一个占位窗口；CI 绿；配置可读写。

---

## Phase 3 — v0.1 功能

下列功能按[开发手册的三个批次](DEVELOPMENT.md#phase-3--按用户操作分批开发)集中验证：

1. 六胶囊主环、数字键 1–6 和[等大副星环](UX.md#31-布局)。五个分类共用副环，设置使用上下两个胶囊，待 [3C 实机复测](PHASE-3C-SMOKE.md)；
2. 设置页骨架 + 四类叶子条目 CRUD + 校验；
3. 应用索引（Start Menu / UWP / App Paths）；
4. Search 浮层 + Apps/Files/Websites/Web + 动作；
5. Everything/Listary/Explorer provider + 诊断；
6. 四终端胶囊 + `wt.exe`/conhost + 管理员；
7. 图标/favicon + 缓存；
8. 双语 + 主题 token（Dark/Light/System、固定强调色、莫奈壁纸取色与减少动效），待 [3C 实机复测](PHASE-3C-SMOKE.md)；
9. 便携模式 + NSIS 安装包；
10. 发布候选版本统一跑完整手测矩阵和性能检查。

**v0.1 验收：**

- 裸 Win/Win+S 可用；失效时可降级到组合键 + 托盘；
- 焦点获取 100/100；窗口内吞、窗口外穿透；
- 六个胶囊内容可编辑，重启保留；
- 搜索能出应用/文件/网页，动作正确；
- 终端四项可用（普通/管理员）；
- 设置页中英切换即时生效；
- 安装版/便携版都能启动；
- 性能按 `TESTING.md` §6 口径测量并记录；超线有结论；
- 无 P0 bug；手测矩阵通过。
- 不承诺读屏可用（随 List 进 v0.2）。

---

## Phase 4 — 加固

- 冷启动/热键延迟/内存/搜索延迟达标；
- 键盘全可达、焦点可见、reduced motion、高对比度；
- 崩溃恢复、日志/诊断；
- 安装包/便携/卸载保留配置；
- README/截图/文档更新；
- 发布 v0.1.0。

---

## v0.2 — backlog

- List 主题（含读屏逃生舱、六 chips）；
- 局部 Acrylic 模糊（先验证与透明窗口共存）；
- favicon `<link rel="icon">` 解析、大小上限；
- 条目拖拽排序；
- 全拼（首字母已在 v0.1）；
- 自动更新 + 更新签名；
- Windows Search / SystemIndex sidecar；
- 拖拽文件夹/URL 到环上；
- 最近使用、搜索历史、pin；
- Steam/Epic 索引；
- token 主题包（只改 token）；
- 每项指定浏览器 / 替代文件管理器；
- 顶层胶囊自定义；
- 嵌套 group 编辑；
- Playwright E2E；
- arm64 构建与真机；
- 触摸/平板手势（与 Android 无关）。

---

## Android（未来）

- 独立仓库、独立技术栈；
- 主要面向平板；
- 共享的只有产品概念/配置语义，不共享 Windows UI；
- 等 Windows v1 稳定后再开，不在本仓库排期。

---

## “Windows 版成熟”怎么定义

v0.1.0 发布后，满足以下条件才考虑 Android：

- 维护者自己每天使用，连续 2 周无 P0/P1 事故；
- 安装版/便携版都能稳定启动；
- 钩子安全模式没有出现“Win 键卡死”；
- 搜索/启动主路径没有阻塞性 bug；
- 文档、诊断、issue 模板可用；
- 至少有 3 个外部用户完成安装并反馈。

---

## 明确不做

Android（本仓库）、插件系统、AI/网页搜索、剪贴板历史、窗口切换、云同步、微软商店、触摸手势、第三方布局代码、Windows Search（v1）、Steam/Epic（v1）、拖拽（v1）、recents/pin（v1）、自动更新（v1）、List 主题（v1）、桌面模糊（v1）。
