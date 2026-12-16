# provider-icon spike (Phase 1b, Windows 11 24H2)

Throwaway experiment. Answers: do Everything IPC (no HTTP), Listary HTTP,
Explorer fallback, probe cache, Shell icons, and `/favicon.ico` work and fail
visibly in settings?

- Timebox: 2 working days. One log page per day (`LOG-TEMPLATE.md` → `../../logs/`).
- Pure framing/URL/cache logic is in `core/provider-logic` (Linux-tested).
  The Windows console probe tests local providers and Shell icon extraction separately.
  Prepare provider cases in parallel with the hook work. Use the selected
  settings window for [round two](../../../docs/DEVELOPMENT.md#15-phase-1-检查清单)
  to verify status changes and icon layout together.
- Pass/fail criteria: `docs/ROADMAP.md` §1.3 and `docs/DEVELOPMENT.md` §15 Provider.
- Everything is IPC-only; never enable HTTP, never auto-start third-party apps.
- Run on Windows only. On Linux run `cargo test -p provider-logic` instead.

Do not productize. Record an explicit pass/fail decision per Q-009.

## 文件搜索服务复测（24H2，普通权限）

从 `spikes/` 运行 `cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon`。在 Windows 的 cmd 中执行：

```bat
provider-icon.exe --providers
```

- 显式 Test 分别使用 Everything 默认实例的 WM_COPYDATA 和 Listary 的本机 API，固定样本为 `notepad.exe`，最多 8 条。只报告数量、状态和耗时。不会启动服务或打开搜索结果。用 `--providers 38431` 指定实际 Listary 端口。仅在打算测试本机 API 时运行此命令。
- Everything 发送和接收共用 1.5 秒期限，检查回复编号、大小、行数、字符串偏移。Listary 用无默认功能的 `ureq` 处理 HTTP 分块和超时，限定 127.0.0.1，禁用代理和跳转，连接超时 100 ms，总超时 1.5 秒。两个探测串行，各有独立期限。
- 回车按缓存检查，`t` 加回车强制刷新，`q` 加回车退出。核对成功 30 秒、首次失败 5 秒、连续失败 30 秒。分别测试 Everything 正常、退出、管理员运行和 Listary API 开关。记录服务版本、状态、结果计数和延迟。MissingWindow 和 Refused 无法区分未安装、未运行或端口错误。只在明确拒绝访问时报告 IpcDenied。若实际 Listary 返回结构不兼容，记录 InvalidReply，勿分享私人路径。
- 两者均连通时选 Everything，仅 Listary 连通时选 Listary，均不可用时显示 ExplorerAction。单独运行 `provider-icon.exe --explorer` 才会打开系统搜索，范围为此电脑，可能较慢。选定栈的设置页、图标布局、UWP 和 favicon 留待 1.2/1.3 联测。

## Shell icon probe

Build on Linux with `cargo xwin build -p provider-icon --target x86_64-pc-windows-msvc`
from `spikes/`. Run the executable on Windows with paths to existing executables,
shortcuts, and folders. It prints all rows with placeholders, then reports icon
availability by row as two COM workers finish. If an icon has not returned within
three seconds, the probe keeps the placeholder and exits without waiting for the
Shell worker to return. The file-type fallback can report a generic icon for
a missing path.

Try one known slow or offline path followed by a local path. Record whether all
placeholders print immediately, the local icon arrives independently, and the
slow row keeps its placeholder at the deadline. UWP and in-window layout checks
remain part of the provider/icon spike.
