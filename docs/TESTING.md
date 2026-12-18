# 测试策略

> 目标：在不拖慢 vibe coding 的前提下，守住钩子、启动、搜索、配置四条主路径。
> [Phase 2 首版手测](PHASE-2-SMOKE.md)和[阶段交接表](PHASE-1-CLOSEOUT.md)记录本轮范围。

---

## 1. 测试金字塔

```text
        manual Windows smoke        ← 钩子/窗口/提权/IME/多屏，必须
      Rust unit tests               ← 逻辑/排序/配置/解析，CI 必跑
    typecheck + lint + fmt/clippy   ← 每次提交
```

v1 **不做 Playwright E2E**；用 Rust 单测 + Windows 手测矩阵覆盖。v0.2 再补 E2E。

---

## 2. 命令（根工作区）

```bash
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

[CI](../.github/workflows/windows-build.yml) 在 Linux 检查工作区，在 Windows 检查原生代码、运行后端测试并构建 OrbitHub 和 gpui-window。交叉编译与打包见 [DEVELOPMENT §8](DEVELOPMENT.md#8-验证命令)。

---

## 3. Rust 单测

优先覆盖“纯逻辑 + 平台边界”：

| 模块 | 用例 |
|---|---|
| `config` | 解析/校验/迁移/原子写/备份/非法 JSON/未来版本/重复 id/自写回声/`name: null`/`origin` |
| `catalog` | lnk 解析、UWP AUMID、App Paths、去重、排除 uninstall、watcher 防抖 |
| `search` | 去抖/取消/queryId、分组/上限、matchTier、策展/索引去重、拼音首字母 |
| `search::providers` | Everything IPC 成功/失败、Listary 端口/状态、Explorer fallback、超时、探测缓存/退避 |
| `icons` | Shell 图标失败兜底、favicon 超时/404/字母头像、缓存 key |
| `platform::launch` | 路径/参数校验、`ERROR_CANCELLED`、wt/conhost 选择、`CommandLineBuilder` 转义、URL scheme 拒绝 |
| `state` | session.lock 正常/异常、clean-exit、安全模式、单实例 |

平台 API 用 trait/注入 mock；不要求 CI 上真的有 Everything/Listary。

---

## 4. Rust 视图逻辑单测

| 区域 | 用例 |
|---|---|
| ranking | 分组、上限、空组隐藏、queryId 丢弃过期结果 |
| i18n | 两套 catalog key 对齐、缺失回退 en、无硬编码文案 |
| theme | token 完整性、reduced motion、布局切换不丢状态 |
| config UI | 条目编辑器字段/校验/重复警告 |
| hotkeys | combo 解析/冲突提示/重置 |
| search UI | IME composition 不触发、键盘动作、右键菜单 |

---

## 5. Windows 手测矩阵

### 开发期间如何减少重复手测

按 [DEVELOPMENT §15](DEVELOPMENT.md#15-phase-1-检查清单) 集中执行。文档、纯逻辑与模拟数据先在 Linux 检查。只有影响 Windows 行为的改动才加入真机清单，未验证的原生行为保持待验。

| 改动 | 本轮真机复测范围 |
|---|---|
| 钩子、触发路由、窗口显示或焦点 | 覆盖受影响入口及降级路径。影响连续触发或焦点获取时，重新跑完整连续 100 次。仅改归还逻辑也要验证下一次唤起。 |
| 几何、DPI 或鼠标命中 | 复测相关显示器、边缘、任务栏和内外点击。若影响焦点，同时按上一行处理。 |
| Provider 或图标 | 复测对应成功、失败、权限、超时与回退路径，观察设置状态和图标占位。 |
| 更换窗口技术栈 | 在选定栈重测原生窗口、钩子到焦点的完整路径和性能。独立 provider 协议的有效记录可沿用。 |

同一构建、环境和操作覆盖多个判据时，只执行一次，分别判定。例如连续用热键唤起 100 次时，同步记录卡键、焦点获取和首帧时间。焦点归还另记，性能按 §6 取样。**不能拼接不同轮次凑足 100 次。** 后续构建仅沿用实现与环境均未受影响、能追溯到原始构建和录屏的结果。影响范围不清时重测相关整条路径。

### 发布候选版本

每个 release candidate 至少跑一遍下列完整矩阵。开发期间的定向复测不能替代发布验收。

| 维度 | 值 |
|---|---|
| OS | Windows 11 24H2（主）、25H2（若可用） |
| 架构 | x64 |
| UAC | 开 / 关 |
| 显示器 | 单屏 / 双屏 / 不同 DPI（100/150/200%） |
| 输入 | 英文 / 中文 IME / 组合输入 |
| 全屏 | 桌面 / 全屏视频 / 全屏游戏（若可） |
| Provider | Everything 运行/未运行/管理员；Listary API 开/关；都没有 |
| 安装 | NSIS 安装版 / 便携 ZIP |
| Shell | Explorer 正常运行 / 重启后 |

### 5.1 钩子

- [ ] 裸 Win 开/关主环；快速连按 100 次无卡键；
- [ ] Win+S 开 Search，再按保持并聚焦。空查询时 Win 或 Esc 返回主环，再按关闭。占位探针只验证路由和窗口焦点；
- [ ] 在编辑器中用鼠标打开原生开始菜单，刚出现和完全展开时分别按 Win、Win+S。对照暂停接管时的 Windows 行为。核对 `start_visible=true`，环不出现、没有焦点失败提示、无新增唤起编号。关闭系统菜单或搜索后验证两种入口自动恢复，核对关闭后打字去向；
- [ ] **1.1 游戏转系统菜单回归。** 用 `5-game.cmd`，自动检测和自选 EXE 各测一组。全屏时分别用 Win、Win+S 打开系统界面，保持界面打开，立即或等待至少 2 秒后再按 Win 或 Win+S。对比暂停接管时的系统行为，应无新唤起编号、无焦点失败提示，Alt+Space 保持注销。核对 `native_win_presses`、`game_handoff`、`shell_foreground`、`start_visible`。核对 `t_ms` 与录屏，关注 Alt+Space 重新注册到再次注销的间隔。关菜单后返回游戏仍放行，切回普通编辑器稳定后三个入口恢复。关闭模式、切屏或游戏退出不应留下持续禁用。
- [ ] 启用游戏模式，在 Direct3D 全屏和手动添加的无边框全屏游戏中分别按 Win、Win+S、Alt+Space，按键交给系统或游戏。每次重新让游戏处于前台并确认 `game_active=true`。检查 Alt+Space 注销和恢复，恢复冲突应提示。另测同一程序窗口化、普通最大化、Alt+Tab、退出、双屏负坐标、清空列表和关闭模式；
- [ ] 先暂停 Win 接管或启动安全模式，再进行全屏切换，确认不会自动开启接管。重启 Explorer 后检查菜单放行仍有效；
- [ ] Alt+Space 兜底；与 PowerToys Run 同时运行时给出冲突提示；
- [ ] Win+E / Win+L / Win+Tab / Win+Shift+S / Win+D 正常；
- [ ] Start 不闪出；
- [ ] 中文 IME 组合不误触发/不误执行；
- [ ] 全屏应用前台按策略抑制；
- [ ] 提权窗口前台；记录 Win 单击时 Start 是否闪现（UIPI 已知限制）；
- [ ] RDP / 锁屏 / 睡眠恢复；
- [ ] 强杀进程后 Win 键回 Start；下次启动安全模式；
- [ ] 关机/注销/重启后**不**进入安全模式。记录 session=end 的 confirmed 和 logoff，重开时检查 previous_clean、had_lock、abnormal 和接管状态。取消注销不能提前清理锁；
- [ ] 60s 定时重装、解锁、显示和睡眠恢复后钩子仍工作，重装失败有提示；
- [ ] 按住 Win 跨越开始菜单或游戏模式切换再松开，确认没有额外触发、Esc、卡键或焦点回抢。
- [ ] 另起一次探针进程，在普通编辑器连续唤起 100/100。核对 Streak、日志 consecutive 和录屏，确认尝试编号未被当作连续计数；
- [ ] 启动按住 Esc 跳过接管。

### 5.2 窗口

- [ ] 光标处出现，贴边/贴任务栏 clamp；
- [ ] 透明、无边框、环大小、置顶、不占任务栏，无闪烁；
- [ ] 双屏 DPI 切换后位置正确；
- [ ] 关闭后直接打字确认焦点还给上一个窗口。分别核对 return_requested_skipped 和 return_unconfirmed，按编号记录 requested=true 的跳过原因；
- [ ] 窗口内透明区点击：关闭且不落到下层应用；
- [ ] 窗口外点击：关闭且落到下层应用（穿透）；
- [ ] 焦点获取失败时重试一次，仍失败则保持隐藏并提示（用提权/前台锁定场景模拟）；
- [ ] 背景为 GPUI 半透明底盘，无桌面模糊；
- [ ] 联合探针运行 `2-settings.cmd`，调整尺寸、最小化、再次从托盘打开。应只有一个普通窗口，关闭后驻留，重开时核对 `saved_size` 和 `opened size`。探针仅会话内记忆尺寸；
- [ ] 联合探针运行 `1-window.cmd`，按录屏核对窗口实际位置以及日志中的 `scale`、`work`、`requested`、`actual`；
- [ ] 全屏不抢焦点。

### 5.3 搜索/启动

- [ ] 应用/文件/网页分组与上限；
- [ ] Shift+Enter 所在文件夹；
- [ ] Ctrl+Enter 管理员；
- [ ] Ctrl+Shift+C 复制结果路径/URL；Ctrl+C 仍是输入框原生复制；
- [ ] URL/搜索引擎；
- [ ] 无 provider 时仅在手动点击后启动 Explorer，确认“此电脑”及搜索内容正确。可用 `8-explorer.cmd` 单独检查。路径错误 3 时只重试一次，核对只打开一次且搜索范围未变。失败时检查 stage、hresult 及适用的 win32，不能只凭 dispatched=true 判定成功；
- [ ] 先单测 Everything。运行 `provider-icon.exe --everything`，分别在 Everything 正常、退出、管理员运行及恢复普通权限后按 `t` 强制刷新。核对 IPC 状态、缓存及退避，日志不应有 Listary 探测记录。无可用结果源时只提示手动 Explorer 动作；
- [ ] 按[联合验证步骤](../spikes/harness/gpui-window/WINDOW-PROVIDER.md)在设置窗核对 Everything 未运行、管理员运行时的受限诊断、恢复、缓存与空结果。普通权限预热后单独测三次 Everything，保持窗口可见，记录非空首屏从工作线程开始到 GPUI 回调的 `everything_page_frame_us`，与 IPC 耗时分开；
- [ ] 图标未返回时保持原布局，断网刷新网站示例显示字母头像，仅查缓存不发请求。用同一会话验证设置窗关闭重开后仍可命中；
- [ ] Listary 端口/API 开关、连接拒绝和超时分类。Everything 可用时 Listary 超时仍选 Everything；
- [ ] 用 exe、文件夹、lnk、UWP 和慢路径核对图标工厂、Shell 回退及超时占位。日志按行号对应样本，确认没有私人路径；
- [ ] 文件不存在/快捷方式损坏的提示。

### 5.4 终端

- [ ] cmd / PowerShell 普通；
- [ ] cmd / PowerShell 管理员（UAC 开/关）；取消 UAC 时静默放弃、不降级；
- [ ] Windows Terminal 已装/未装；
- [ ] cwd 生效（普通 + 管理员）；wt 失败退 conhost。

### 5.5 配置/主题/语言

- [ ] 手改 JSON 热重载；
- [ ] 自写配置不触发回声重载；
- [ ] 坏 JSON 不白屏；文件另存为 `config.invalid-<ts>.json`；
- [ ] 设置页有未保存修改时外部修改 → 横幅，不静默覆盖；
- [ ] 导入/导出；合并时冲突 UUID 重新生成；
- [ ] 便携模式 `.\data`；
- [ ] 中英切换即时；
- [ ] 深浅色/强调色；
- [ ] reduced motion。

---

## 6. 性能检查

| 指标 | 方法 | 预算 |
|---|---|---|
| 冷启动 | 秒表/日志（进程启动 → 首帧可交互） | <2s |
| 热键到可见 | 钩子 QPC 时间戳到 GPUI 首帧回调，取 p50/p95 | <100ms |
| 空闲内存 | 任务管理器/Process Explorer；**OrbitHub 单进程工作集**，隐藏 5 分钟后 | <150MB |
| 应用搜索 | 后端日志 | <30ms |
| 文件首屏 | 日志（Everything 热） | <300ms |
| 安装包 | 文件大小 | <30MB |

- 同一轮 Windows 测试内连续测 3 次取中位数，记录 Windows 版本、硬件和电源模式。GPUI 无 WebView2 子进程。旧版 `GetTickCount64` 数据只作初测。新版探针记录 `first_frame_us` 和隐藏 5 分钟后的 `idle_rss_median_bytes`，注明 Linux 交叉编译或 Windows CI 构建。
- 预算为**软目标 + 触发线**：超 150MB 记录并修 `DECISIONS.md` Q-005；实测 >250MB 或冷启动 >3s 时强制评估换栈/砍功能。

---

## 7. CI 门禁

- `cargo fmt --check`、`clippy -D warnings`、`cargo test`；
- `cargo build --release` 成功，打包阶段验证 NSIS 和便携 ZIP；
- 产物上传 + SHA256；
- 无 secret/大文件泄漏。

CI 不能替代 Windows 手测；钩子/焦点/DPI 必须在 Windows 11 24H2 真机上跑矩阵，VM 结论只作参考、不算通过。

---

## 8. 缺陷报告

包含：

- 版本/commit、Windows build、UAC 状态；
- 显示器/DPI、输入法；
- 复现步骤、期望/实际；
- 日志（`%LOCALAPPDATA%\OrbitHub\logs`）；
- 是否安装 Everything/Listary、是否管理员运行；
- 截图/录屏（钩子/窗口问题尤其需要）。

不要贴含敏感路径/命令行的完整日志；先脱敏。
