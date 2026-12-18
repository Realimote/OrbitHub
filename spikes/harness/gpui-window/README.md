# gpui-window — Phase 1b hook and window probe

On 2026-12-16 the maintainer adopted Rust + GPUI 0.2.2 (A-007), superseding
A-001. This probe continues to test Win32 integration on Windows 11 24H2.
See the [game handoff retest](#handoff-retest-2026-12-17) and [combined 24H2 checklist](WINDOW-PROVIDER.md).
Phase 1b closed on 2026-12-18. See the [handoff](../../../docs/PHASE-1-CLOSEOUT.md) for outstanding checks.

## Design constraints

- `gpui` and the `windows` crate are **`[target.'cfg(windows)'.dependencies]`** so the
  Linux workspace (`cargo test --workspace`) stays green — on Linux this crate is a
  trivial stub; GPUI is only pulled when the target is Windows.
- `src/main.rs`: `#[cfg(windows)]` real path; `#[cfg(not(windows))]` prints
  "run on Windows 11 24H2".
- All Win32 interop (transparency, click-through, focus, tray, hotkey) lives behind
  safe wrappers; reuse `src/backend/platform-logic` for hook classification /
  session-lock / command-line logic rather than re-implementing it.
- No telemetry or automatic provider queries. Only the explicit dual test probes Listary on loopback. The optional website refresh fetches the fixed HTTPS icon. The product uses separate views.

## Build (development is Linux-only — A-004)

From `spikes/`, with Rust for `x86_64-pc-windows-msvc`, cargo-xwin, Python 3
and LLVM (`llvm-rc`) installed, run:

```bash
python3 harness/gpui-window/build-linux.py
```

The helper prints the ZIP and Release exe paths. GPUI 0.2.2 runs its shader
and manifest build steps only on a Windows host. Plain Linux Release builds
lack `shaders_bytes.rs`; debug binaries look up HLSL files on the build host.
The helper stages a temporary GPUI copy, embeds the original HLSL and PerMonitorV2
manifest, and uses Windows D3DCompiler_47 to compile the shaders at startup.
It leaves the registry cache alone. Native [Windows CI](../../../.github/workflows/windows-build.yml)
continues to use precompiled shaders. Record the build path when comparing
startup times. Both variants need real-machine testing.

## 第一轮定向复测（Windows 11 24H2）

解压 Linux 构建的 `gpui-window-x64.zip` 到可写目录，普通权限双击 `run.cmd`，日志自动追加到同目录的 `gpui-window.log`。若只有 Release exe，可在其目录打开 **cmd.exe** 运行下列命令。
用 `>>` 保留多次启动的记录。只需分享本轮日志，上传前检查是否需要脱敏。

```bat
gpui-window.exe 2>>gpui-window.log
```

1. **原生开始菜单放行。** 在记事本放好光标。鼠标点击开始按钮，在刚展开和完全展开时分别试 Win 和 Win+S。应与暂停接管时的 Windows 行为一致，不出现环或 Launcher focus not acquired。关掉系统菜单或搜索，再按 Win、Win+S 分别唤起 Ring、Search，关闭后直接打字验证去向。
2. **托盘 Quit 后重启探针，从隐藏状态连续热键唤起 100 次。** 环中心的 Streak 显示连续成功数，# 是总尝试编号。以实际按键为准，漏触发也要记下。用裸 Win 或 Win+S，等中心显示本次来源和编号再关闭。Search 仍是焦点占位，重复 Win+S 保持 Search，按一次裸 Win 或 Esc 回 Ring，再按一次关闭。也可以单击窗口内部直接关闭。观察新编号、漏触发、卡键、输入去向和点击穿透，保留录屏。100 次期间不要穿插托盘或 Alt+Space，结束后单独测它们、热键冲突、失败提示、多屏 DPI 和点外关闭。
3. 做一次连续隐藏 5 分钟以上的测试。等日志写出 3 个工作集样本及中位数。按 [TESTING §6](../../../docs/TESTING.md#6-性能检查) 记录各次测量。
4. 验证下方安全模式和恢复场景。正常结束请从托盘选 **Quit**。关控制台或强杀会留下异常退出记录。

| 日志字段 | 判读 |
|---|---|
| `id` / `source` | 唤起编号和入口。可见时的页面切换、重新聚焦和关闭均不增加分母。 |
| `hook_focus` / `consecutive` | 成功显示并验证焦点的次数 / 已观察到的钩子唤起尝试，以及连续成功数。失败、托盘或 Alt+Space 唤起会打断连续计数。`best` 保留本进程最高连续数，须与实际按键核对。 |
| `first_frame_us` / `p50_us` / `p95_us` | Windows 单调时钟（QPC）到 GPUI 首次帧回调，单位微秒。分位数只取最近 100 个有效钩子样本。帧回调不能证明屏幕已完成显示。 |
| `start_observer` / `subscribed` | 系统可见性接口和事件订阅状态。订阅失败时使用定时检查，同时独立判断前台宿主。 |
| `start_visible` | true 期间裸 Win、Win+S 归 Windows，不产生唤起编号。false 后还须检查游戏保护状态。 |
| `native_win_presses` | 两次检查间在放行状态下开始的 Win 按键次数，包含组合键，不能单凭计数判断系统动作。 |
| `shell_foreground` | 前台为 SearchHost 或 StartMenuExperienceHost。即使可见性接口返回 false，仍放行 Win 和 Win+S。 |
| `game_handoff` | 全屏信号消失后仍处于游戏切换保护。检查过渡期间 `game_active` 仍为 true，Alt+Space 未重新注册。 |
| `game_mode` / `custom_games` | 游戏模式开关和自选 EXE 数量。 |
| `game_active` / `alt_space` | true 时 d3d 或 custom 标明检测来源。检查 Alt+Space 的 unregistered、registered 或冲突提示。 |
| `focus_initial` / `focus_retry` | 初次检查未通过时异步复查。重试记录附加状态、错误码、前台请求返回值和解除附加结果。最终按同一 id 的 focused 判定。 |
| `cleanup` | 未成功显示的尝试仅记录清理，单独核对关闭后的 return。 |
| `frame_missing=true` | 帧回调前已关闭，未计入延迟分位数。 |
| `return` | immediate 即时确认，pending 后约 100 ms 只读复查。delayed 表示稍后确认，unconfirmed 需核对输入去向，superseded 表示已再次唤起。skipped 表示放弃归还，例如外部点击。 |
| `idle_rss_median_bytes` | 隐藏满 5 分钟后每秒采集一次，共 3 次的中位数。再次显示重新计时。 |

### 游戏模式（探针，默认关闭）

1. 通过 `gpui-window.exe --game-mode` 启用，或右击托盘，点击 Game mode 切换。On 表示启用自动检测。全屏 Direct3D 由系统信号判断，未报告该信号的游戏可以手动添加。
2. 点击 Add game EXE 选择游戏实际运行的 EXE。可重复添加，添加后自动启用。只在前台程序路径匹配且客户区覆盖整个显示器时应用自选规则。路径不写日志，退出后清空。Clear custom games 只清空列表。
3. **优先复测游戏切到系统菜单。** 从全屏游戏按 Win 或 Win+S 打开系统界面，保持界面打开，立即再按 Win 或 Win+S。重新开始，第二次按键前等至少 2 秒。交叉测试两种按键，观察是否有误唤起、焦点失败提示或 Alt+Space 提前注册。返回游戏后再单独测试三个入口。Windows 或游戏可有自己的反应，Orbit Hub 不应弹出。窗口化或切换至普通编辑器后再测试三个入口。另测主动暂停接管后切走不会自动恢复接管。
4. 前台切换由事件触发，同一窗口全屏变化通过 100 ms 定时器复核。请记录切换瞬间的漏放行或恢复延迟。日志应记录状态变化，实际按键去向需录屏核对。

### 安全模式与恢复

- 启动时按住 Esc，或强杀后在同一会话重新启动。确认裸 Win 交还系统、Alt+Space 和托盘仍可用。用 **Enable Win takeover** 手动恢复，**Pause Win takeover** 暂停。暂停或安全模式中，显示、解锁、睡眠恢复和 60 秒定时器都不能自动恢复接管。
- 正常模式下检查 `hooks refreshed` 的 timer、show、unlock、resume、display 来源，确认组合键不被重复触发。测试取消注销后继续使用，以及正常注销、关机或退出后不误入安全模式。
- 探针独占 `%LOCALAPPDATA%\OrbitHub\gpui-window\<sessionId>\owner`，同目录存放 `session.lock` 和 `clean-exit`。读写失败、锁损坏或已被另一进程占用时禁用接管。启动时间由系统时间减开机时长估算，容差 2 秒，手动大幅校时可能影响异常退出识别。

## Pass criteria (DECISIONS A-007 — observable, on real Windows 11 24H2)

1. **Build** — cross-compile (Linux) or CI produces a runnable exe.
2. **Window** — transparent + borderless + ring-sized + always-on-top + skip-taskbar;
   appears at the cursor on the cursor's monitor; per-monitor DPI; work-area clamp.
3. **Click** — inside the transparent window area swallows the click and closes;
   outside clicks pass through and close.
4. **Focus** — 100/100 focus acquisition after the hotkey; one `AttachThreadInput`
   retry; on failure do not show + toast; return focus on close.
5. **Trigger / tray** — bare Win / Win+S via `platform-logic`; tray + "Show launcher";
   Alt+Space fallback.
6. **Perf** — measure idle memory + hotkey-to-visible per `docs/TESTING.md` §6;
   re-baseline Q-005 (no WebView2 child processes).

The stack decision is closed. Keep native validation results separate per
criterion and build. Record remaining failures in 1.1 or 1.2.

## Windows 11 24H2 smoke test (2026-12-16)

The maintainer reported no visible problems running `gpui-window.exe`.
The run confirmed the executable worked. Focus return required a targeted retest.

- `gpui-window.log` contains 26 shows and 26 closes. Close reasons were bare Win
  (12), other trigger (5), inside click (5), Esc (3) and outside click (1).
  PowerShell repeated the first 16 ms sample in `CategoryInfo`. Count it once.
- Four closes logged `could not restore focus to the previous window` after
  inside clicks (lines 9 and 50), bare Win (38) and Esc (47).
  `restore_foreground` could not confirm the previous foreground window at
  that point. The log does not show where the next keystroke landed.
- The 26 `hotkey-to-visible` samples were 0 ms × 9, 15 ms × 8 and 16 ms × 9
  (p50 **15 ms**, p95 **16 ms**). That build used `GetTickCount64` and logged
  after revealing the window. It did not time the first rendered frame or
  identify the opening trigger. These figures are preliminary.

**Retest focus first.** Open the ring over a text editor with an active caret.
Close separately with Esc, bare Win and an inside click. Type a character
without clicking again and record its destination alongside any warning.
For an outside click, check that the clicked app receives the click and keeps
focus. Record acquisition and return separately in the daily log.

## Windows 11 24H2 hotkey run (2026-12-16)

Build `842ae763530dc15584b093d46fcc5a5c5145f18d6b7e04646b00e555f07d7917`, clean exit.
**Criterion 4 unmet.** 105/124 hook opens succeeded (WinTap 83/99,
WinSearch 22/25), longest streak 55. Three tray opens succeeded.
IDs 102–104, 108–122 and 127 failed after `attached=false`. The maintainer
recalls triggering over Start. The old trace lacks the foreground identity
and attachment error. Treat that scenario as a reproduction lead.
19 WinSearch toggles closed the old placeholder. Recheck X-011 above.

Among 108 closes, 22 returns were immediate, 83 confirmed on recheck,
and three skipped on outside click/deactivation. Exclude 19 immediate
records from aborted opens. ID 106 closed before the frame callback.
The last 100 valid hook frames had p50 14.623 ms and p95 19.749 ms.
No idle memory measurement or recording was supplied.

## Windows 11 24H2 retest (2026-12-16)

Linux x64 cross-build SHA256
`a6d06b03578455d557ce420698115ee7617284932151178ab70c6a1d8615d4d5`.
The executable matches the log header. The probe exited cleanly.

| Observation | Result |
| --- | --- |
| Hook opens | WinTap 54/57, WinSearch 45/47. **99/104, longest 96** (IDs 9–104). Criterion 4 remains open. |
| Failed IDs | 1, 5, 6, 7, 8. Both foreground requests failed, attach error 5, cleanup hidden. No Start match was logged. The trace cannot identify the foreground app or confirm toast delivery. |
| Returns | 46 immediate and 43 delayed confirmations. Nine outside clicks and one deactivation skipped transfer. No unconfirmed returns. Verify actual typing and click delivery separately. |
| Timing | 99 first-frame callbacks, none missing. p50 16.981 ms, p95 25.379 ms. Three idle working-set samples after five minutes hidden, each 73,408,512 bytes (70.01 MiB). |
| Hook refresh | 99 show and 9 timer events, none reporting keyboard loss. No tray or Alt+Space opens in this run. |

No recording, hardware or power profile was supplied. Keep the Start scenarios
and the uninterrupted editor run in separate processes. Compare the screen
recording against the log to include missed presses.

## Windows 11 24H2 split runs (2026-12-16)

Build `0d527a25d9486452c12ab67a41c17e03ded315e1ebacffe0ee3a6af926d8cec8`,
Linux cross-build. Both runs exited cleanly. The package checksums and log
headers match. Keep the runs separate.

| Metric | Ordinary window (focus.log) | Native Start test (start.log) |
| --- | --- | --- |
| WinTap / WinSearch | 71/71 and 45/45 | 2/6 and 1/6 |
| Hook focus | **116/116 consecutive** | **3/12**, IDs 7–9 succeeded then closed on deactivation |
| Fallback | No attempts | Alt+Space 1/1, tray 1/1 |
| Returns | 40 immediate, 74 delayed, 2 outside clicks skipped | 1 immediate, 4 skipped (including 3 deactivations) |
| Timing | Last 100 frames p50/p95 15.459/20.061 ms, no missing frames | Only three valid hook frames |
| Idle working set | 66,207,744 bytes (63.14 MiB) in all three readings | No idle sample |

IDs 1–6, 10, 13 and 14 failed in start.log. Both focus requests failed,
attachment reported error 5, and cleanup kept the launcher hidden. The
maintainer confirmed the native menu stayed open and Windows showed a
notification. All 14 foreground classifications were Other. The trace does
not establish the foreground process identity. No recording was provided to
check missed triggers, typing destinations or what caused the deactivations.

## Windows 11 24H2 Start detection (2026-12-16)

Build `4ed7d4d8f803` exited cleanly. All nine attempts with SearchHost
foreground (IDs 1–5, 7–9, 12) reported shell visibility and one verified
Start window. Posting Escape succeeded, but the maintainer still saw the
menu and the failure toast. All nine attempts logged attach error 5 and
hidden cleanup. IDs 6, 10 and 11 opened with Other foreground and then
deactivated. This is **0/9 with confirmed Start visibility**, 3/12 overall.

The current probe removes the Escape path and observes Start before routing
input. Intentional pass-through must be checked against system behavior.
It contributes neither a success nor a failure to the ordinary focus run.

## Game handoff (2026-12-16)

Windows 11 24H2 build `a769e8749e85` produced three separate logs.

| Run | Evidence |
| --- | --- |
| focus.log | 100/100 consecutive hotkey acquisitions, no missing frames or unconfirmed returns. First-frame callback p50/p95 16.959/22.552 ms. Median idle working set 66,961,408 bytes (63.86 MiB). |
| start.log | Five native Win presses were logged. All 11 launcher activations succeeded, including 9 hook activations, Alt+Space and tray. Native presses do not increment the activation count. |
| game.log | 26/29 acquisitions. IDs 4, 6 and 7 (Win, Win+S, Win) failed with attach error 5. All three stayed hidden. The maintainer observed the focus failure notification after opening the system menu from a game. |

The old trace shows the Direct3D signal clearing and Alt+Space registering
before the shell reported visibility, sometimes with no visibility event.
It does not identify the foreground process at each failure. The revised
probe checks the foreground host independently. After a forwarded Win, it
bridges the loss of fullscreen for 500 ms. A visible shell keeps the guard
active for its entire lifetime and for 500 ms after the last observation.
Repeated presses in the gap cannot extend the guard. The keyboard hook
performs no process or COM queries.

## Handoff retest (2026-12-17)

Reviewed three separate Windows 11 24H2 logs from Linux-built x64 probe `582a1f425434`. All ten package checksums matched. The recorded observations apply to that build only.

| Log | Observations |
| --- | --- |
| game.log | Six handoffs, 12 native Win presses, no activation ID or Alt+Space re-registration inside the guards. All nine observed activations were WinTap outside protection and acquired focus. Lines 16–19, 26–29 and 49–52 show registration followed by renewed fullscreen suppression. The old log cannot establish duration or foreground intent. |
| start.log | Four native Win presses. After dismissal, WinTap 2/2, WinSearch 2/2, Alt+Space 1/1 and tray 1/1. |
| focus.log | 100 consecutive acquisitions (50 of each hook source), 98 inside clicks and 2 toggles. Return confirmed 58 immediately and 42 on recheck. No missing frames. First-frame callback p50/p95 16.610/22.720 ms. Idle working set samples 66,838,528 / 66,838,528 / 66,834,432 bytes, median 63.74 MiB. |

All three sessions logged clean exit. No recording or machine profile accompanied the logs. Actual keystrokes, repeat timing, typing destinations, click delivery, custom games and the three transitions above remain open. No new provider run was supplied. The maintainer still owns acceptance.

## Joint retest (2026-12-18)

The maintainer returned window, settings and recovery logs from 24H2 x64 build
`b05a042b4d84`. All 12 package checksums matched. No recording or machine
profile was available. [Provider results](../provider-icon/README.md#joint-retest-2026-12-18)
cover the same session group.

- Window IDs 1–23 were bare Win activations. All acquired focus and supplied
  a frame callback (p50/p95 19.608/38.491 ms). All rectangles matched at
  150% in a 2560 × 1528 work area, including all corners. No other DPI was logged.
- Six immediate and 14 delayed returns were confirmed. Outside clicks 21–22
  skipped restoration by design. Four native Win presses while Start was visible
  produced no activation. ID 23 succeeded on retry but skipped a requested
  return on toggle. The old trace cannot explain why or establish click delivery
  and typing destinations. Keep this run separate from previous 100/100 runs.
- Settings reopened at the saved 925.3333 × 698 size. Recovery logged one
  clean startup, unlock and timer refreshes without keyboard loss, pause and
  clean exit. No forced-exit restart or system shutdown was logged.

The [closeout checklist](WINDOW-PROVIDER.md) targets these gaps. New logs count
`return_requested_skipped` separately from `return_unconfirmed`. Look for
`reason=NoPrevious`, `Launcher`, `InvalidTarget`, `NoForeground` or
`ForegroundChanged`. Intentional outside clicks use `NotRequested`.
A confirmed session end triggers cleanup. A cancelled one leaves the live lock
alone. Check the next startup report against the recorded operation.

## Closeout retest (2026-12-18)

All 12 checksums matched for 24H2 x64 build `2e48be87e2f5`. One native Win
press passed through Start. Window IDs 1–5 acquired focus (four WinTap, one
WinSearch). Escape returned Search to Ring before closing. Three immediate
and one delayed focus return were confirmed. The outside click intentionally
skipped restoration. No requested return was skipped. Frame callback p50/p95
was 19.095/34.265 ms. The log cannot establish where clicks and typing landed.

Recovery logged four starts. A missing clean marker with a stale lock triggered
safe mode. After clean exit, takeover was enabled. Session end was confirmed
with logoff=false, followed by clean exit and another normal start. The log
does not distinguish shutdown from restart or show manual re-enabling in safe
mode. No hook or window change is required by these traces.

See the [Explorer retest](../provider-icon/README.md#explorer-retest-2026-12-18)
and [focused checklist](WINDOW-PROVIDER.md).

## Combined window and provider probe

After building both probes, run `python3 harness/gpui-window/package-linux.py` from `spikes/` with the same target directory. The joint ZIP in `spikes/target/` includes [the checklist](WINDOW-PROVIDER.md) as `START-HERE.txt`.

- `gpui-window.exe --settings` or the settings tray item opens or activates one ordinary window. Close and reopen to check its session-local size and cache. Quit via the tray. The optional second argument replaces the fifth icon sample. Use `ORBIT_PROBE_LANG=en-US` for English probe controls.
- The dedicated worker uses the shared `provider-icon` library in process. Everything probes use IPC, the dual test also checks Listary at 127.0.0.1:38431. Only a fresh, nonempty Everything-only page records `everything_page_frame_us` from worker start to a GPUI frame callback. Keep the window visible. The log omits filenames. Review recordings for private names.
- The website refresh button requests `https://www.rust-lang.org/favicon.ico` directly with a three-second timeout and up to three HTTPS redirects. Cache-only reads stay offline. The cache lives until Quit.
- `t_ms` is milliseconds since probe startup. Native Win counts are sampled on the tray thread. Compare policy and Alt+Space events with the recording. The launcher's `scale`, `work`, `requested` and `actual` fields support DPI checks. Use a fresh focus session without settings for the idle baseline.

## Implementation notes

### What exists (throwaway spike code)

| File | Contents |
| --- | --- |
| `src/main.rs` | Windows entry → `win::run()`; Linux stub prints the A-007 message. |
| `src/layout.rs` | Pure ring geometry: 480×480 logical ring, six capsule centres (12 o'clock, clockwise), per-monitor DPI scaling, cursor-centred placement, work-area clamp. 10 Linux unit tests. |
| `src/win/interop.rs` | Launcher-window Win32 wrappers (the `hook`/`tray` modules carry their own documented `unsafe` sites): cursor/monitor/work-area/DPI queries, `EnumDisplayMonitors` order → GPUI display index, `HWND` from `raw-window-handle`, `WS_EX_TOOLWINDOW` + `HWND_TOPMOST` + DWM no-round-corners, `SetForegroundWindow` + one `AttachThreadInput` retry, focus restore, show/hide, Start-menu mask key injection, working set and focus checks. |
| `src/win/policy.rs` | Start visibility subscription, foreground notifications and optional fullscreen game detection on the tray thread. |
| `src/win/hook.rs` | Dedicated `WH_KEYBOARD_LL` + `WH_MOUSE_LL` thread. Classifies input, masks Start, and queues launcher commands. Replaces each hook every 60 s after its replacement is installed. Outside mouse-down closes and passes through. |
| `src/win/tray.rs` | Hidden top-level window, `Shell_NotifyIconW`, tray menu, `Alt+Space`, and balloon toasts. Re-adds the icon on `TaskbarCreated` and retries while Explorer is unavailable. |
| `src/metrics.rs` | Trigger counts, best streak, stale frame rejection, latency percentiles and idle RSS sampling. |
| `src/session.rs`, `src/win/takeover.rs` | Exclusive lock storage, `SessionGuard`, startup policy, worker ownership and graceful shutdown. |
| `src/win/view.rs` | GPUI `RingView`: translucent disc + six labelled capsule placeholders; Esc navigates back or closes, and inside left click closes. |
| `src/win/mod.rs` | Controller: hidden window kept alive (GPUI wake-ups need an open window), per-trigger reposition/show/focus-verify/close/restore, latency log, quit path. |

### Approach decisions (and why)

- **Transparency**: gpui 0.2.2's Windows `set_background_appearance(Transparent)`
  maps to `SetWindowCompositionAttribute(hwnd, {AccentState:
  ACCENT_ENABLE_TRANSPARENTGRADIENT})`. It is composition-based, **not** a
  documented per-pixel-alpha guarantee (`UpdateLayeredWindow`/`WS_EX_LAYERED` is
  not used). The colour-key / layered-window fallback is deliberately **not**
  implemented yet. If the translucent
  disc shows an opaque black square, add `WS_EX_LAYERED` +
  `SetLayeredWindowAttributes` colour keying (or `UpdateLayeredWindow`) behind
  `interop.rs`.
- **Borderless**: `WindowKind::PopUp` in gpui 0.2.2 → `WS_EX_TOOLWINDOW` +
  `dwStyle = 0` (borderless overlapped window, *not* `WS_POPUP`), which sidesteps
  the Zed #14063 `WS_POPUP` crash path. Skip-taskbar is then enforced through
  `WS_EX_TOOLWINDOW`; no `ITaskbarList::DeleteTab` needed.
- **Show/hide**: gpui 0.2.2 exposes **no** show/hide API on Windows
  (`PlatformWindow::hide` is a no-op; `Window::activate_window` replays a stale
  stored placement, so it cannot be reused per trigger). The spike therefore
  keeps the window open for the process lifetime and toggles it with raw
  `SetWindowPos(..., SWP_SHOWWINDOW)` / `ShowWindow(SW_HIDE)`. Keeping one open
  window is also required for GPUI's `PostMessage`-based executor wake-ups.
- **Focus** uses `SetForegroundWindow` with one retry attached to the current
  foreground thread. After detach, the launcher verifies both foreground and
  native keyboard focus before clearing the temporary empty window region. It
  hides on failure and reports a tray balloon. On close it restores the previous
  window if the launcher still owns the foreground.
- **Trigger**: the hook callback never blocks, never touches UI/disk/network; it
  feeds the Linux-tested `platform-logic` classifier. It masks Start and submits
  the replacement bare Win release in one batch. Incomplete injection preserves
  the physical key event and queues a diagnostic. Normal hook refresh preserves
  key pairs in progress. Confirmed hook loss resets tracking before the next input.
- **Known GPUI limitations**: no public show/hide, no
  skip-taskbar/topmost API, `HasDisplayHandle` is `unimplemented!()` on Windows,
  no platform accessibility (acceptable per U-014 for v0.1), pre-1.0 API churn.

### A-007 evidence and remaining checks

| Criterion | State |
| --- | --- |
| 1. Build | **Pass.** Linux cross-build linked and a Windows exe ran on 24H2. |
| 2. Window | No visible issue reported. Check transparency, styles and multi-monitor placement at each DPI and work-area edge. |
| 3. Clicks | Both close paths logged. Verify whether the underlying app receives each click. |
| 4. Focus | Ordinary runs 116/116, 100/100 and 100/100. Retest game handoff (1.1) and verify the typing destination on close (1.2). |
| 5. Triggers / tray | WinTap, WinSearch, Alt+Space and tray logged. Verify X-011 and conflict handling. |
| 6. Performance | Latest ordinary run p50/p95 16.610/22.720 ms, idle 63.74 MiB. Repeat per [TESTING §6](../../../docs/TESTING.md#6-性能检查). |

### Not implemented / deliberately stubbed

- `ITaskbarList::DeleteTab` (unnecessary with `WS_EX_TOOLWINDOW`).
- Layered-window transparency fallback (only if needed).
- Full application single-instance forwarding, persistent settings and search input.
- Automatic detection uses the shell's Direct3D signal. Verify custom EXEs,
  video, borderless games, IME, UAC and RDP separately on real hardware.
- Test verification of these changes is pending on Windows. The latest 24H2 logs
  cover the previous build.

### Windows 11 24H2 checks for the first round

Run these checks alongside the [hook cases](../../../docs/DEVELOPMENT.md#15-phase-1-检查清单).
Use one continuous 100-trigger run for both records when the hook and focus paths
are the same. Check for missed triggers as well as successful shows. Keep the
forced failure test separate. Use the recording to cross-check the observed attempt count.

1. Run the exe; tray icon appears; "Show launcher" shows the ring.
2. Bare Win tap opens/closes; Start menu does **not** open; no stuck Win key
   afterwards (type into another app). Win+S opens; Win+E still opens Explorer.
3. Ring is genuinely transparent around/behind the disc (no black square).
4. No taskbar button, no Alt+Tab entry; stays above a normal window.
5. Position: cursor monitor at 100 %, 150 %, 200 %, negative-origin secondary
   monitor, and near each work-area edge/taskbar.
6. Esc / inside click closes; clicking another window closes the launcher *and*
   that click reaches the other window.
7. 100 consecutive trigger cycles: every show is focused (typing goes to the
   launcher, not the previous app); on a forced failure a balloon appears and no
   focusless window remains; focus returns to the previously focused app.
8. Latency/memory from `docs/TESTING.md` §6; record in the spike log.
