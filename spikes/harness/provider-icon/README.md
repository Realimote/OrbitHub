# provider-icon spike (Phase 1b, Windows 11 24H2)

Throwaway experiment. Answers: do Everything IPC (no HTTP), Listary HTTP,
Explorer fallback, probe cache, Shell icons, and `/favicon.ico` work and fail
visibly in settings?

- Timebox: 2 working days. One log page per day (`LOG-TEMPLATE.md` → `../../logs/`).
- Pure framing/URL/cache logic is in `src/backend/provider-logic` (Linux-tested).
  The Windows console probe tests local providers and Shell icon extraction separately.
  Prepare provider cases in parallel with the hook work. Use the selected
  settings window for [round two](../../../docs/DEVELOPMENT.md#15-phase-1-检查清单)
  to verify status changes and icon layout together.
- Pass/fail criteria: `docs/ROADMAP.md` §1.3 and `docs/DEVELOPMENT.md` §15 Provider.
- Everything is IPC-only; never enable HTTP, never auto-start third-party apps.
- Run on Windows only. On Linux run `cargo test -p provider-logic` instead.

Do not productize. Record an explicit pass/fail decision per Q-009.

## 文件搜索服务复测（24H2，普通权限）

从 `spikes/` 运行 `cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon`。日常开发优先检查 Everything IPC，在 Windows 的 cmd 中执行：

```bat
provider-icon.exe --everything
```

此模式只测试 Everything。无需安装或配置 Listary，也不会连接其端口。回车检查缓存，`t` 加回车强制刷新，`q` 退出。先确认正常运行时返回 Connected，再手动退出 Everything 并刷新，最后恢复普通权限运行并刷新。空结果仍算连通。不可用时显示手动 Explorer 动作，不会自动打开。控制台 IPC 耗时不含界面绘制。

### 双服务兼容性测试

需要检查 Listary 或两个服务的优先级时再运行以下命令：

```bat
provider-icon.exe --providers
```

- 双服务 Test 分别使用 Everything 默认实例的 WM_COPYDATA 和 Listary 的本机 API。两种测试模式均使用固定样本 `notepad.exe`，最多 8 条。只报告数量、状态和耗时。不会启动服务或打开搜索结果。用 `--providers 38431` 指定实际 Listary 端口。仅在打算测试本机 API 时运行此命令。
- Everything 发送和接收共用 1.5 秒期限，检查回复编号、大小、行数、字符串偏移。Listary 用无默认功能的 `ureq` 处理 HTTP 分块和超时，限定 127.0.0.1，禁用代理和跳转，连接超时 100 ms，总超时 1.5 秒。两个探测串行，各有独立期限。
- 回车按缓存检查，`t` 加回车强制刷新，`q` 加回车退出。核对成功 30 秒、首次失败 5 秒、连续失败 30 秒。分别测试 Everything 正常、退出、管理员运行和 Listary API 开关。记录服务版本、状态、结果计数和延迟。MissingWindow 和 Refused 无法区分未安装、未运行或端口错误。只在明确拒绝访问时报告 IpcDenied。若实际 Listary 返回结构不兼容，记录 InvalidReply，勿分享私人路径。
- 两者均连通时选 Everything，仅 Listary 连通时选 Listary，均不可用时显示 ExplorerAction。单独运行 `provider-icon.exe --explorer` 才会打开系统搜索，范围为此电脑，可能较慢。选定栈的设置页、图标布局、UWP 和 favicon 留待 1.2/1.3 联测。

## 1.2 / 1.3 联测

`gpui-window.exe --settings` 直接链接本探针库，两个可执行文件可独立运行。[操作顺序与记录要求](../gpui-window/WINDOW-PROVIDER.md)随联合包提供。设置页只显示 Everything 的文件名，日志保留计数。缓存命中只展示状态和剩余时间，空结果仍可连接。按下双服务测试按钮才访问本机 Listary。两种入口都不自动启动服务。设置页在无可用来源时提供手动 Explorer 动作。

Shell 工作线程把位图复制为 BGRA 数据后释放句柄。设置页逐格换图，控制台保留按行诊断。网站图标由设置探针单独处理，控制台不联网抓图。联测结果见下文。

## 2026-12-16 真机记录

24H2 复测包 `9d9e3070d690` 的 Everything IPC 在 22 ms 内返回 8 条，选中 Everything。Listary 在 115 ms 后报告 Timeout，负缓存 5 秒。旧日志未区分超时阶段，无法据此判断 API 开关或端口。本轮未采集图标、缓存命中或 Explorer 动作。

后续构建 `3532f6dd2784` 的 Everything IPC 返回 8 条，耗时 24 ms，选中 Everything。Listary 在 115 ms 报 ConnectTimeout，负缓存 5 秒。尚不能据此判断 API 是否开启。4 个图标先全部输出占位。Explorer 和 Windows 目录在 139 ms、计算器 UWP 在 287 ms 取得工厂图标，缺失文件在 278 ms 回退到通用图标。以上为该批次开始后的累计时间。图像质量、布局、慢路径、缓存与 Explorer 搜索动作仍需手测。

新版的 ConnectTimeout 表示连接阶段超时。其他可识别的超时阶段记录在 timeout_phase。超时保留 Error，仅明确拒绝连接映射为 ApiDisabled。请用实际端口分别在 API 开、关状态复测。标准输入重定向时只执行一次，不打印交互提示。

同日 `8da01a2d1c0a` 的 `--everything` 单独测试在 17 ms 内返回 8 条，选中 Everything，正缓存 30 秒。日志无 Listary 探测。此值仅为单次 IPC 测量。

## Shell icon probe

Build on Linux with `cargo xwin build -p provider-icon --target x86_64-pc-windows-msvc`
from `spikes/`. Run the executable on Windows with paths to existing executables,
shortcuts, and folders. Rows use input order and omit paths from the log. The workers request a 256 px
icon via `IShellItemImageFactory` with `SIIGBF_ICONONLY`, then fall back to
`SHGetFileInfoW` and finally a generic file type. The probe releases the
bitmap after copying its pixels. Verify image quality in the settings window.
It prints all rows with placeholders, then reports icon
availability by row as two COM workers finish. If an icon has not returned within
three seconds, the probe keeps the placeholder and exits without waiting for the
Shell worker to return. The file-type fallback can report a generic icon for
a missing path.

Try one known slow or offline path followed by a local path. Record whether all
placeholders print immediately, the local icon arrives independently, and the
slow row keeps its placeholder at the deadline. UWP and in-window layout checks
remain part of the provider/icon spike.

## Joint retest (2026-12-18)

24H2 联合包的设置窗使用内嵌库，构建 `b05a042b4d84`。本轮没有单独运行控制台。Everything 三次各返回 8 条，IPC 用时 24、31、20 ms，首屏回调 42.033、38.401、28.510 ms。中间有服务停启，未取得连续三次热查询。正缓存命中，未运行时首次缓存 5 秒，连续失败 30 秒，强制测试恢复连接。四行工厂图标及缺失文件通用图标在 259 ms 内全部返回。布局、空结果、提权受限和 Listary 正常响应仍待验。

settings.log 第 34 行记录 Explorer 动作失败，旧版未保留错误码。新版在后台线程初始化 STA，通过 ShellExecuteExW 请求系统默认处理程序打开同一个 search-ms URI。设置窗和 `--explorer` 都记录失败阶段（com 或 open）、HRESULT 和适用时的 Win32 代码。调用成功后还需目视核对“此电脑”与查询内容。参见 [Microsoft ShellExecuteExW](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecuteexw)。

第 58、61 行显示缓存为空、显式刷新也未取得图标。completed=true 只表示操作结束。按 P2 延至 Phase 3 Websites 验证刷新、重开命中和失败时的字母头像，本轮不请求网站。

## Explorer retest (2026-12-18)

24H2 设置窗构建 `2e48be87e2f5` 的 settings.log 第 18、21、24、50 行全部为 `stage=open hresult=0x80070003 win32=3`。系统报告找不到路径，尚不能单凭错误码确定具体缺失路径。Everything 空查询样本已连接且 0 条，两次恢复查询各 8 条，首屏回调为 37.122、28.778 ms，正缓存命中。没有 IPC 拒绝记录。5 行 Shell 图标在 231 ms 内返回。

新版设置窗和 `8-explorer.cmd` 共用显式动作。按 S-003 首次请求，仅当打开阶段返回路径错误 3 才按 [Microsoft 的 Shell 位置语法](https://learn.microsoft.com/en-us/windows/win32/shell/search-protocol-crumb)改用 MyComputerFolder 重试一次。新日志标明 scope 和 dispatched，仍需目视确认“此电脑”搜索范围。两次失败后保留 open_known_folder 错误，不再重试。

网站图标两次刷新均未取得图片，旧日志只记录操作结束。新版区分仅查缓存、实际命中及刷新失败，失败时显示字母头像并记录失败阶段。取图成功路径继续按 P2 跟踪。

定向包控制台 `c2cf6c54d51b` 的 13 项文件校验均匹配。运行 `8-explorer.cmd` 时初次打开报告错误 3，随后 `scope=MyComputerFolder dispatched=true`。维护者确认资源管理器只打开一次且显示结果。该阻塞已解除。地址栏范围和查询词保留至 Phase 3 实测。见[交接表](../../../docs/PHASE-1-CLOSEOUT.md)。
