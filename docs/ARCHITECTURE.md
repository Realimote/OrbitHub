# 运行时架构

> 对应图：[`diagrams/orbit-hub-runtime.html`](diagrams/orbit-hub-runtime.html)
> 决策契约：[`../DECISIONS.md`](../DECISIONS.md)
> 状态机：[`diagrams/orbit-hub-state.html`](diagrams/orbit-hub-state.html)

---

## 1. 目标与约束

Orbit Hub 是一个 Windows 11 启动器，核心约束：

- **快**：热键到可见 <100ms（常驻），搜索主路径无阻塞。
- **不打扰**：非提权、无遥测、无后台联网、不自动启动第三方。
- **安全**：全局键盘钩子必须可回退；管理员动作显式 UAC。
- **可维护**：前端不碰 Win32；所有平台能力在 Rust 侧收口。
- **可迭代**：Ring/List 两套渲染器共享一个后端；主题只换 token/布局。

---

## 2. 进程与线程模型

**一个非提权 Rust 进程。**

```text
┌──────────────────────────── OrbitHub.exe (non-elevated) ───────────────────────────┐
│                                                                                    │
│  GPUI views                              Rust services                            │
│  ├─ launcher window (Ring/List)          ├─ command handlers                       │
│  └─ settings window                      ├─ search orchestration                   │
│                                          ├─ catalog / providers                    │
│                                          ├─ config / icons / logs                  │
│                                          └─ tray & single-instance                 │
│                                                                                    │
│  Hook thread (Win32 message loop)                                                  │
│  └─ WH_KEYBOARD_LL → classify → enqueue (never block) → coordinator                 │
│                                                                                    │
└────────────────────────────────────────────────────────────────────────────────────┘
```

- **UI thread**：GPUI 窗口与视图。不做磁盘/网络/COM 阻塞调用。
- **Rust workers**：命令、搜索、provider、配置、图标。异步/线程池。
- **Hook thread**：独立的 Win32 消息循环；回调只做键位分类和入队。绝不调用 UI、配置、磁盘、网络。
- **Hook watchdog**：同一线程上的定时器每 60s 重装钩子；解锁/显示/睡眠恢复时也重装。重装失败写日志 + 托盘状态。
- **Coordinator**：接收钩子事件，决定 show/hide/back/search；设置窗口位置后再显示，避免闪烁。
- **Tray / single-instance**：系统托盘、第二次启动唤起已有实例。

> 线程划分是设计约束。工作线程与 GPUI 通过类型化消息或异步任务通信，但“钩子回调不阻塞”是硬要求。

---

## 3. 窗口

### 3.1 launcher

- 透明、无边框、置顶、不占任务栏、不可缩放、默认隐藏。启动器跳过 GPUI 0.2.2 自绘标题栏的客户区留边，在隐藏时移除原生标题栏和可调整边框，刷新窗口尺寸计算，并请求 DWM 隐藏描边。设置窗口保留系统装饰。
- 尺寸按星环/子环/结果浮层的最大边界 + 安全 margin；**不做全屏 overlay**。
- 背景是 GPUI 半透明底盘；v0.1 不做桌面模糊（局部 Acrylic 留 v0.2 评估）。
- 出现：读取光标位置 → 选显示器 → 工作区 clamp → 设置窗口位置 → show → 前端入场动画。
- 出现后**固定**；不持续跟随鼠标。
- 关闭：Esc / 再按 Win / 点环外 / 失焦；关闭后把焦点还给之前的窗口。
- **点击语义**：窗口内透明区域 = 关闭并吞掉这次点击；窗口外 = 穿透并关闭（不挂第二个全局钩子）。
- 全屏独占应用前台时默认不弹（可配白名单）。
- **焦点**：获取失败时重试一次（`AttachThreadInput`）；仍失败则不显示窗口 + toast，禁止显示一个吃不掉键盘的 launcher。
- v1 **不做逐像素穿透**；窗口内的透明区域由前端处理为“关闭”。

### 3.2 settings

- 普通可缩放窗口，任务栏可见，记住尺寸/位置。
- 左侧固定侧边栏：General / Files / Websites / Applications / Terminal / Search / HotKeys / Appearance / 关于。
- 与 launcher 共享 GPUI 组件、i18n、主题 token，但独立窗口实例。

1b 联合探针只在本次运行中记住设置窗尺寸和测试状态。托盘发送 `Command::Settings`，GPUI 复用同一窗口。视图以 `Action` 向独立工作线程提交请求，按 `Event` 更新结果、图标和完成状态。工作线程在同一进程内调用 `provider-icon` 库，Shell 线程只传出像素，不跨线程传递 COM 接口或 GDI 句柄。控制台探针可单独运行。联合探针不写产品配置。

### 3.3 焦点归还

显示前记录前台 HWND；关闭时尝试恢复。若前台已变化/已销毁，忽略失败并记录 debug 日志。不要为了抢焦点做全局 Alt 注入等 hack；如必须，单独 spike 评估。

获取焦点失败时，短暂附加到当前前台窗口所属线程，然后重试一次 `SetForegroundWindow`。解除附加后验证前台 HWND 和实际键盘焦点。仍失败则**不显示**窗口，给出 toast 并记录诊断计数。窗口 spike 要求钩子触发后 100/100 获得键盘焦点，达不到就按可降级入口处理（T-001）。

---

## 4. 模块

| 模块 | 职责 | 关键约束 |
|---|---|---|
| `platform::hotkey` | 裸 Win/Win+S 分类、组合键放行、Start mask、安全模式、session lock | 回调只入队；独立线程；可一键停用 |
| `platform::launch` | `ShellExecuteEx`、`runas`、`wt.exe`/conhost、`ms-settings:`、默认浏览器、UWP | 不拼 shell 字符串；每次 UAC；失败 toast |
| `platform::shell` | Start Menu/UWP/App Paths 扫描、文件选择器、Shell 图标 | COM 调用集中在平台层 |
| `platform::tray::menu` | 打开时按外观设置绘制原生菜单项 | 保留命令、勾选和键盘导航，高对比度下使用系统绘制 |
| `bookmarks` | 响应网站选择器请求，在后台读取本地书签 | 不访问历史、网络或浏览器进程，仅读取选择器所需的名称和网址 |
| `catalog` | 应用索引、去重、watcher、排除 uninstall | 内存索引；图标懒加载 |
| `search` | 查询编排、provider、排序、取消、结果上限 | 本地/文件不同防抖；不合并 provider |
| `config` | 读取/校验/迁移/原子写/热重载/备份 | 失败保留 last good；`schemaVersion` |
| `icons` | Shell 图标、favicon、字母头像、缓存 | 3s 超时；可关闭 favicon；无第三方服务 |
| `state` | 托盘、单实例、session lock、诊断 | 无遥测；本地日志 |
| `commands` | 进程内 Rust 接口 | 视图调用后端的唯一入口，统一请求、结果和事件类型 |

### 4.1 钩子路由（关键）

通常裸 Win 单击开主环，Win+S 开 Search，其他 Win 组合正常。先判断以下两项，任一要求放行时不发起对应动作。

- **原生开始菜单。** 1b 托盘线程订阅 `IAppVisibilityEvents`，前台变化及定时检查通过 `IsLauncherVisible` 校正。Explorer 重启后重连，独立检查前台 SearchHost 或 StartMenuExperienceHost。任一信号为真即放行，COM 的否定通知不能清除前台宿主标志。钩子仅读原子标志。放行期间已按下的 Win 直到松开都归 Windows，已被接管的 S 完成原有按键配对。
- **游戏模式。** 托盘通过 `Command::SetGameMode` 异步提交单字段编辑，保存成功后沿用配置事件同步策略和设置页。正式版在启动及配置更新时读取 `settings.takeover` 中的开关和 EXE 列表，探针仍使用会话开关。托盘线程观察系统 Direct3D 全屏信号，另对自选 EXE 比较前台进程完整路径与客户区是否覆盖所在显示器。前台变化时更新，同一窗口切换全屏通过 100 ms 定时器复核。生效时放行 Win 两入口并注销 Alt+Space 等已注册的组合键。游戏中放行过 Win 后，全屏信号消失时保留 500 ms 以覆盖切换动画。确认开始菜单或搜索后持续保护，最后一次确认后再留 500 ms 等待游戏恢复。过渡期内重复按键不能自行续期。关闭游戏模式立即清除保护。退出保护时尝试原键注册。托盘和窗口控制器复查已排队的触发，避免状态改变后继续唤起。暂停、安全模式与独占全屏限制独立生效。
- 正式版在独立线程选择 EXE，按保存后写配置。探针仅保留本次运行的选择。程序路径不写入日志，不自动执行选中的程序。放行发生在窗口状态机之前，环内转移不变。

设计要点：

1. 分别跟踪左/右 Win、Ctrl、Alt、Shift。预先按住修饰键或同时按住两个 Win 键时，按组合键处理。
2. 组合键（Win+E/L/Tab/...）一律放行；不拦截、不回放。
3. 裸 Win 松开时用一次 `SendInput` 提交未分配 VK 的按下/松开和合成 Win 松开。整批成功才接管，部分或全部失败时放行真实松键。
4. Win+S 先屏蔽 Start，再接管 S 的按下、连发和松开。先松 Win 时也继续处理已经接管的 S。屏蔽失败就放行本次 S，成对保留其按下和松开。
5. 钩子回调做分类、输入处理和命令入队。窗口和诊断交给 coordinator。
6. 每 60s 在钩子线程先装新钩子，再卸原钩子。装新失败时保留原句柄并给托盘提示。确认原键盘钩子已被静默摘除时重新同步分类器。`session.lock` 覆盖进程异常退出。
7. 启动按住 Esc：本次不装钩子。
8. 连续两次异常退出：保持停用，直到用户手动开。
9. 关机/注销/更新重启：处理 `WM_QUERYENDSESSION`/`WM_ENDSESSION`，写 clean-exit 标记后再删 lock；lock 记 PID + sessionId + bootTime。
10. 提权窗口前台：`SendInput` 屏蔽 Start 可能被 UIPI 拒绝，允许 Start 闪现；记为已知限制，hook spike 实测并记录。

> 不追求“吞掉所有 Win 组合再回放”。那是更高的风险面，v1 不做。

### 4.2 启动服务

- 应用：`.lnk` / `.exe` / UWP AUMID；args/cwd；管理员 `runas`。
- 文件夹：Explorer 打开。
- URL：默认浏览器；仅 http/https（v1）。
- 终端：`wt.exe cmd.exe` / `wt.exe powershell.exe`；无 Terminal 时 conhost；管理员 `runas`；cwd 默认 `%USERPROFILE%`。
- `runas` 用户取消（`ERROR_CANCELLED`）= 静默放弃，不降级、不 toast；只有 wt 缺失或 ShellExecuteEx 真失败才退 conhost。
- 所有启动经 `CommandLineBuilder`：用户输入永不插值；args 按 `CommandLineToArgvW` 转义；cmd 元字符单独处理。提权后的 cwd 传递由 spike 验证，失败写已知限制。
- 失败：toast + 日志；不静默失败。

### 4.3 搜索

- 本地条目/应用：120ms 防抖；文件：250ms。
- 请求带 query id；新请求取消旧请求。
- 结果：Apps / Files / Websites / Web；上限 8/8/4/1。
- 排序：组序 → matchTier（exact / prefix / word-prefix / fuzzy）→ curated > indexed → 名称长度。
- 去重：策展项与索引项按解析目标/AUMID 去重（策展胜）；文件结果按完整路径去重。
- Provider：Everything IPC → Listary HTTP → Explorer 动作；同一时间一个活动 provider；文件结果带徽标。
- Provider 状态不再只在启动/设置页更新：每次文件查询实时探测（带缓存与退避），失败即降级。
- 详情见 [`SEARCH.md`](SEARCH.md)。

---

## 5. 进程内 Rust 接口（草案）

> 名称可在脚手架阶段调整；原则是**类型化、最小面、前端不碰 Win32**。

### 5.1 Commands

| Command | 作用 |
|---|---|
| `get_config` | 返回完整配置 + 校验状态 |
| `save_config` | 校验、原子写、广播 `config-changed` |
| `reload_config` | 手动热重载 |
| `search` | 统一搜索入口（query id、scope） |
| `launch_item` | 按 item id / 结果 id 启动 |
| `open_settings` | 显示/聚焦设置窗口 |
| `open_windows_settings` | `ms-settings:` |
| `get_provider_status` | provider 卡片状态 |
| `test_provider` | 测试连接 |
| `refresh_app_index` | 手动刷新应用索引 |
| `pick_folder` / `pick_file` | 设置页选择器 |
| `fetch_favicon` | 添加/刷新网站图标 |
| `get_diagnostics` | 版本、provider、日志目录 |
| `quit` | 退出 |

### 5.2 Events

`config-changed`、`provider-status-changed`、`show-launcher`、`hide-launcher`、`search-results`、`toast`。

### 5.3 原则

- 请求、响应与事件使用共享 Rust 结构体和枚举。耗时操作交给后台任务，视图在 GPUI 主线程处理结果。
- 前端不读写 config 文件；只通过命令。
- 搜索结果带 `kind`（app/file/folder/url/web/command）、`source`（curated/indexed/file/web）和 `provider`。
- 错误返回结构化 code + message；前端只做展示，不猜原因。

---

## 6. 数据流

### 6.1 打开主环

```text
LL hook (Win up, no combo)
  → channel
  → coordinator: read cursor, pick monitor, clamp, set position
  → try focus (retry once with AttachThreadInput)
      ├─ ok → show launcher → frontend: main ring state
      └─ fail → abort + toast (never show a focusless window)
  → ring hover/click; typing enters Search
```

### 6.2 搜索

```text
Win+S / click Search / type
  → frontend: search mode
  → invoke search(queryId, query)
  → core: local matches + app index + provider
  → search-results event
  → frontend: grouped list
```

### 6.3 启动

```text
Enter/click result
  → invoke launch_item(resultId)
  → core: resolve item / target
  → platform::launch: ShellExecuteEx (runas if needed)
  → hide launcher + restore focus
  → toast on failure
```

### 6.4 配置

```text
settings UI edit
  → save_config
  → validate → backup → atomic write → config-changed
  → launcher reloads menus/hotkeys/theme
```

---

## 7. 信任边界与安全

- **进程边界**：Orbit Hub 进程非提权；管理员动作通过 `runas` 弹 UAC。进程内没有“提权模式”。
- **前端边界**：GPUI 只加载本地打包资源；不加载远程页面；不执行用户提供的 HTML/JS。
- **配置边界**：配置是用户数据，但 `command`/`app` 条目可以执行程序。只在用户显式点击/回车时执行；不在加载/搜索时执行。
- **Provider 边界**：Everything/Listary 是本机第三方；只读取搜索结果；不自动启动；失败降级。
- **网络边界**：无后台请求；favicon 在添加/刷新时直连站点；Web 只在用户选择 Web 行时开浏览器。
- **主题边界**：v1 只内置布局 + token；第三方 token 包不能执行代码。

详见 [`SECURITY.md`](SECURITY.md)。

---

## 8. 失效模式

| 失效 | 行为 |
|---|---|
| 钩子线程崩溃 | OS 脱钩；写日志；下次启动 `session.lock` → 安全模式 |
| 钩子被静默摘除 / UI 卡死 | 进程不退出；60s 自愈重装；连续失败托盘提示；不依赖下次启动 |
| 关机/注销/更新重启 | `WM_QUERYENDSESSION`/`WM_ENDSESSION` → clean-exit 再删 lock；不判异常 |
| 焦点获取失败 | 重试一次（`AttachThreadInput`）；仍失败不显示 + toast + 诊断计数 |
| launcher 显示失败 | 记录日志 + toast；托盘/组合键仍可用 |
| provider 状态过期 | 每次文件查询实时探测（带缓存与退避），失败即降级 |
| provider 不可用 | 状态卡片 + Files 组提示；仍可用其他 provider/Explorer |
| 配置校验失败 | 保留 last good；设置页显示错误；不白屏 |
| 图标提取失败 | 占位图标；不阻塞列表 |
| favicon 超时/404 | 字母头像；可手动换图 |
| Explorer 重启 | 托盘/单实例不受影响；不崩溃 |
| 全屏/提权窗口 | 按策略抑制或显示；记录已知限制 |

---

## 9. 性能预算

| 指标 | 预算 |
|---|---|
| 冷启动 | <2s |
| 热键到可见（常驻） | <100ms |
| 空闲内存 | <150MB |
| 应用搜索 | <30ms |
| 文件首屏（Everything 热） | <300ms |
| 安装包 | <30MB |
| 配置加载 | <50ms |

实现注意：图标懒加载、列表虚拟化（若需要）、搜索取消、避免在 UI 线程做 COM/磁盘、待机动画在隐藏时暂停。

预算是**软目标 + 触发线**：实测超 150MB 记录并修 `DECISIONS.md` Q-005；>250MB 或冷启动 >3s 时强制评估换栈/砍功能。测量口径（单进程工作集、首帧回调 p50/p95）见 [`TESTING.md`](TESTING.md) §6。

---

## 10. 正式工程结构

根工作区的 `orbit-hub` 生成单个普通权限的 `OrbitHub.exe`。启动时通过当前交互会话的 Local 互斥体判重（X-013）。后启动的进程只向托盘窗口投递显示星环或打开设置两种固定请求，随后退出。首个进程在启动 GPUI 和钩子之前加载配置、选择语言。

| 路径 | 责任 |
|---|---|
| `src/backend/` | 平台、配置与排序、文件来源三个纯逻辑 crate |
| `src/platform/` | 单实例、钩子、托盘、焦点及窗口控制器，处理类型化命令 |
| `src/config.rs`、`src/session.rs` | 配置文件适配、便携路径和会话标记 |
| `src/launch.rs`、`src/platform/launch.rs` | 类型化启动请求、目标校验、参数编码、后台 STA 与 Shell 调用 |
| `src/ring.rs`、`src/layout.rs` | 星环方向、胶囊几何、子环选择和滚动、窗口位置 |
| `src/ui/`、`src/theme.rs`、`src/i18n/` | GPUI 星环和设置编辑器、主题与双语文案 |
| `spikes/harness/` | 回归工具，gpui-window 通过 Rust 的 `#[path]` 复用原生控制器并提供独立诊断视图 |

星环通过 `Command::Navigate(Some(CategoryId))` 进入分类或搜索，`Navigate(None)` 返回或关闭。窗口控制器与 GPUI 使用同一个 `Page` 类型，使热键和窗口内操作遵循同一回退规则。控制器在打开星环和设置窗口时传入系统动画偏好，两个视图通过 `theme::motion_enabled` 应用主题覆盖。`src/ui/orbit.rs` 绘制轨道、图标与主环中心点。主环中心点和虚线只提供视觉反馈。副环返回箭头的位置与虚线起点共用 `src/ring.rs` 的中心偏移，点击后发送 `Navigate(None)`。仅可见且活跃的动效请求下一帧。设置页通过已有 `Command::Settings` 打开。

`RingView` 每帧只绘制一组轨道和胶囊。`ring::Orbit` 计算主环或副环的方向、中心和尺寸，胶囊和指向线共用这些坐标。`Children` 将最多八个可见位置映射到启用项序号，设置页的两个固定动作沿用同样的布局。副环切入搜索时保留原环淡出并停止接收胶囊点击。

主轨高光按本次唤起时间计算，进入子环不重置。主动收起时，控制器通过 `RingView::begin_close` 取得剩余时长，异步定时发送 `Command::FinishClose`。仅当前收起请求的时间戳匹配时才隐藏并尝试归还焦点。再次触发会取消待处理的收起。失焦、窗外点击、目标接受启动、打开设置以及关闭动效时不等待动画。窗口探针仍直接隐藏。

主环与副环共用 `caption`。GPUI 根据字体与字形排版后的行宽、图标与键帽之间的可用宽度决定滚动距离。`ring::caption_offset` 提供首尾停顿和往返时间曲线。沿用主环帧时钟，进入搜索或切页清除停留状态。

选择 `monet` 时，星环、设置和输入框共用一个 GPUI 后台任务。每 5 秒通过 `runtime::Wallpaper` 查询当前壁纸。`src/platform/wallpaper.rs` 在当前会话里查找已运行的 wallpaper32.exe 或 wallpaper64.exe。读取其安装目录的 config.json（上限 16 MiB），按用户和上次选择的显示器解析 [selectedwallpapers](https://steamcommunity.com/app/431960/discussions/2/3270186971434794978/)。尝试本地图片或项目目录内的预览图，project.json 限 1 MiB。只读取静态图或首帧，不启动第三方进程、不执行壁纸项目。找不到可用图像时回退到 `SPI_GETDESKWALLPAPER`。所有来源仅允许本地固定盘，跳过重解析点和离线文件。路径、写入时间或长度变化才重新解码，文件上限 32 MiB，单边不超过 8192 像素，解码分配预算 96 MiB。`src/monet.rs` 将图像缩放到 112 × 112 以内，用 [material-colors](https://docs.rs/material-colors/0.5.0/material_colors/) 提取种子色并生成两套 Tonal Spot 色板。内存只保留选择路径、文件标识与色板，配置和日志均不写入图片、路径或像素。选回预设后停止取色。

`src/lens.rs` 参考 [Glassloom 的独立胶囊着色器](https://github.com/cloakyard/glassloom/blob/a384f99c6b18e8be52b0e1b5630870f4fc58bf71/shaders/glass.wgsl)，用胶囊轮廓的距离和法线计算折射。弯曲区域宽度随端部半径变化，沿切线取样内置中性光场与轨道，分别计算边缘反射、暗边、聚光和透明度。保留中心与边缘的相对明暗，玻璃层在前版 alpha 基础上乘以 0.75 后取整，正文区中心由 103/255 降至 77/255。保留 GPUI 0.2.2，无第三方渲染器补丁。玻璃不读取桌面或壁纸。

`src/ui/glass.rs` 在后台按当前主副环的可见项数、角度与宽度生成 8 档高度、2 倍分辨率纹理。星环只缓存当前布局，原始像素少于 8 MiB。中心点、返回、搜索和空状态另用一组固定尺寸纹理，主副环切换时复用。结果与提示面板按圆角矩形计算折射并保留文字底色。每帧选取最接近当前展开高度的纹理，按实际轮廓裁剪，再叠加随主轨高光方向变化的反光和清晰前景。纹理准备期间或绘制失败时使用中性渐变，关闭实验开关后取消等待并释放缓存。`Palette::capsule` 隔离文字、图标、键帽与材质配色。轨道继续使用窗口主题。旧手测参数 `--liquid-glass` 只在本次进程预览，首次成功保存该开关后以配置为准。

Phase 3C 中，星环提交已渲染的配置快照、分类和条目 UUID。启动线程复核当前条目、启用状态与终端默认值，拒绝过期目标。编辑器单独提交测试草稿。Windows 设置使用固定的 `ms-settings:` 系统动作。文件检查、COM 和 Shell 调用在单独的 STA 工作线程完成，同时仅接受一个启动。GPUI 接收结果，按本次唤起编号和页面处理关闭。失败只记录错误类别或系统错误码。

应用支持绝对 .exe / .lnk 路径，纯 AUMID 走应用激活管理器，不接受提权和工作目录。终端优先使用 WindowsApps 下的 wt.exe 别名，禁用首选或参数、目录含分号时直接走 conhost。wt 不可用或调用失败时按原权限回退并提示。取消 UAC 时不重试。PowerShell 7 自定义项使用 Program Files 下的标准安装位置。启动成功仅表示系统接受请求，实际工作目录和打开结果由 24H2 手测确认。

设置页以 `EditRequest::Set` 发送单项偏好及预期旧值。`Change` 按分类 ID 和条目 UUID 合并编辑，排序按相邻两个可见条目的 UUID 交换。`Hotkeys` 一次更新四个普通组合、两个系统开关、游戏模式与自选游戏路径。编辑规则位于 `src/editor.rs`，表单和快捷键页位于 `src/ui/settings/`。`src/ui/input.rs` 使用 GPUI 输入接口，`src/text.rs` 处理 UTF-16 组合范围与 UTF-8 选区转换。

配置线程串行处理编辑与文件观察，重新读取磁盘，保留无关修改。同一字段冲突时由用户选择 `Reload` 或明确覆盖。保存沿用现有校验、备份和原子写入，成功后复用下面的配置事件。500 ms 内路径、时间戳、大小和内容哈希相符的自身写入不重复发布。

配置线程每 150 ms 检查文件元数据，每约 2 秒复核内容哈希以发现保留时间戳的替换。静默 300 ms 后按启动规则校验，仅对有效文件原子更新 last-good。线程通过 TrayControl::ConfigChanged 传递配置快照与恢复状态。托盘发布快照，按需更新 Win 钩子和普通组合，再用 Command::ConfigChanged 通知 GPUI 刷新星环和已打开的设置。钩子回调只用既有触发器副本。配置无效时保留当前快照，不重启钩子。

src/logging.rs 通过 tracing 仅收集本程序事件。独立线程从有界队列写入 stderr 和本地日志，队列满时丢弃新记录。按 UTC 日与 1 MB 分段，启动及轮转时清理，保留最近 7 个日历日且合计不超过 10 MB。搜索只记批次与耗时。

### Phase 3D 搜索与图标

网站选择器提供两种独立来源。选择 Firefox HTML 时，`runtime::browse_bookmarks` 在独立线程打开文件对话框并解析用户指定的 UTF-8 文件，最大 32 MiB。`html5gum` 只提取锚点的标题与网址，解码 HTML 实体，不运行脚本、不加载资源、不读取 Firefox 数据库。两种来源复用网址校验、去重及草稿流程。

选择浏览器配置时扫描本机四种 Chromium 浏览器的 `Default` 与 `Profile N` 目录。每个 `Bookmarks` 文件上限 32 MiB，无法读取、超限或损坏时跳过该文件。递归解析文件夹，用启动层校验网址并去重。候选列表只保留在选择器内，选中后用新 UUID 创建普通网站草稿，复用编辑器保存路径。

应用选择器复用目录线程的只读快照。手动刷新通过 `runtime::rescan` 请求完整扫描，目录线程合并请求，发布新快照后通知等待者。排序去重在后台执行。编辑器通过现有条目保存命令提交选中的应用。

GPUI 的 RingView 在主环、副环和搜索页共用一个 Input。src/ui/view/results.rs 在组合完成后分别调度本地和文件任务。src/search.rs 按查询代次合并，保存手动选择，丢弃旧批次。隐藏窗口、切走页面和变更配置都会让旧结果失效。启动请求仍交给原有工作线程检查。

src/platform/catalog.rs 在 STA 读取开始菜单快捷方式、AppsFolder 和 App Paths，发布内存快照。src/platform/files.rs 串行管理 Everything IPC 和回环地址上的 Listary API。启动、进入搜索设置和手动测试时用固定样例探测已启用服务。查询失败依次降级，有效空结果结束查找。

src/ui/icons.rs 保留 GPUI 图像并在淘汰时释放。src/platform/icons.rs 隔离 Shell STA 与网站下载队列。仅新增网站或手动刷新可进入下载队列，下载前再次检查开关。缓存文件名按源站图标地址的 SHA256 生成。便携模式由 portable.txt 决定，配置线程仅在标准模式同步当前用户的登录启动项。

---

## 11. 主要风险

1. **Win 钩子边缘行为**（游戏/反作弊/提权/RDP/IME）。→ Phase 1 spike + 安全模式 + 文档。
2. **GPUI 透明窗与焦点**。→ Phase 1 spike；必要时用 Win32 调整。
3. **Listary 7 API 实际返回**。→ 安装实测；不足则降级 Everything/Explorer。
4. **Everything IPC ACL**（管理员运行时）。→ 引导 Service + 非提权运行；不做 HTTP 兜底。
5. **内存/启动**。→ 窗口 spike 先量（单进程工作集）；超 150MB 记录并修 Q-005；>250MB 触发换栈评估。避免大依赖；图标懒加载。
6. **设置页范围过大**。→ 先做四类叶子条目 CRUD + 设置页骨架 + hotkeys + provider；外观 token 后置。

---

## 12. 非目标（v1）

Windows Search、双进程/本地 HTTP、插件系统、第三方布局代码、自动更新、Android、触摸手势、云同步、遥测、桌面模糊、全屏 overlay、窗口外点击吞掉（v0.2 评估）。
