# gpui-window — Phase 1b-0 stack-decision spike (A-007, GPUI candidate)

**Status: pending-spike.** This is a *candidate* evaluation, not the adopted stack.
`DECISIONS.md` **A-001 stays locked to Tauri** until this spike passes its criteria
and the maintainer explicitly declares it (Q-009). Do not treat GPUI as adopted.

## Purpose

Answer one question with the smallest possible code: **can a single Rust binary
built on GPUI deliver the Orbit Hub launcher window semantics on Windows 11 24H2?**
If yes, GPUI replaces the A-001 frontend layer (Tauri/React/TS/Vite/Tailwind/Motion/
Zustand/`tauri-specta`) with one Rust binary and no WebView2. The Win32 backend logic
and the `spikes/core/*` pure-logic crates (217 hermetic tests) are stack-independent
and unchanged.

This harness is throwaway spike code (Phase 1), not the app scaffold.

## Design constraints

- `gpui` and the `windows` crate are **`[target.'cfg(windows)'.dependencies]`** so the
  Linux workspace (`cargo test --workspace`) stays green — on Linux this crate is a
  trivial stub; GPUI is only pulled when the target is Windows.
- `src/main.rs`: `#[cfg(windows)]` real path; `#[cfg(not(windows))]` prints
  "run on Windows 11 24H2".
- All Win32 interop (transparency, click-through, focus, tray, hotkey) lives behind
  safe wrappers; reuse `spikes/core/platform-logic` for hook classification /
  session-lock / command-line logic rather than re-implementing it.
- No telemetry, no network, no v0.2 scope, no app scaffold.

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

1. **先试开始菜单。** 在记事本里放好光标，鼠标点任务栏开始按钮，按裸 Win。重复一次改按 Win+S。分别在刚展开和完全展开时试。确认开始菜单收起、中心显示 Ring 或 Search，关闭后直接打字落在记事本。观察是否有多余的 Esc、启动器闪现或开始菜单重新打开。若失败，记下操作顺序和编号，确认提示可见且托盘仍可用。不要用强杀来退出。
2. **然后从隐藏状态连续热键唤起 100 次。** 用裸 Win 或 Win+S，等中心显示本次来源和编号再关闭。Search 仍是焦点占位，重复 Win+S 保持 Search，按一次裸 Win 或 Esc 回 Ring，再按一次关闭。也可以单击窗口内部直接关闭。观察新编号、漏触发、卡键、输入去向和点击穿透，保留录屏。100 次期间不要穿插托盘或 Alt+Space，结束后单独测它们、热键冲突、失败提示、多屏 DPI 和点外关闭。
3. 做一次连续隐藏 5 分钟以上的测试。等日志写出 3 个工作集样本及中位数。按 [TESTING §6](../../../docs/TESTING.md#6-性能检查) 记录各次测量。
4. 验证下方安全模式和恢复场景。正常结束请从托盘选 **Quit**。关控制台或强杀会留下异常退出记录。

| 日志字段 | 判读 |
|---|---|
| `id` / `source` | 唤起编号和入口。可见时的页面切换、重新聚焦和关闭均不增加分母。 |
| `hook_focus` / `consecutive` | 成功显示并验证焦点的次数 / 已观察到的钩子唤起尝试，以及连续成功数。失败、托盘或 Alt+Space 唤起会打断连续计数。`best` 保留本进程最高连续数，须与实际按键核对。 |
| `first_frame_us` / `p50_us` / `p95_us` | Windows 单调时钟（QPC）到 GPUI 首次帧回调，单位微秒。分位数只取最近 100 个有效钩子样本。帧回调不能证明屏幕已完成显示。 |
| `start_menu=true` | 识别到系统 StartMenuExperienceHost。dismiss=Ok(true) 只代表定向消息已投递，changed 表示观察到前台切换。 |
| `focus_initial` / `focus_retry` | 初次检查未通过时异步复查。重试记录附加状态、错误码、前台请求返回值和解除附加结果。最终按同一 id 的 focused 判定。 |
| `cleanup` | 未成功显示的尝试仅记录清理，单独核对关闭后的 return。 |
| `frame_missing=true` | 帧回调前已关闭，未计入延迟分位数。 |
| `return` | immediate 即时确认，pending 后约 100 ms 只读复查。delayed 表示稍后确认，unconfirmed 需核对输入去向，superseded 表示已再次唤起。skipped 表示放弃归还，例如外部点击。 |
| `idle_rss_median_bytes` | 隐藏满 5 分钟后每秒采集一次，共 3 次的中位数。再次显示重新计时。 |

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

**Failure shape:** A-001 Tauri stays; or evaluate iced / egui / raw Win32+Skia in the
same spike. The maintainer declares pass/fail per Q-009 and records it in
`DECISIONS.md` A-007 + a dated log page (`spikes/logs/`, see `LOG-TEMPLATE.md`).

## If it passes

GPUI becomes the window/UI layer; lift `spikes/core/*` into the backend; the
`tauri-window` harness is superseded by this one. A-001 is marked superseded with a
dated entry; A-002/Q-003/Q-004/Q-005 are amended in the same change.

## Windows 11 24H2 smoke test (2026-12-16)

The maintainer reported no visible problems running `gpui-window.exe`.
**Continue testing (A-007 pending).** The run confirms the executable works.
Focus return needs a targeted retest before a stack decision.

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

## Implementation notes

### What exists (throwaway spike code)

| File | Contents |
| --- | --- |
| `src/main.rs` | Windows entry → `win::run()`; Linux stub prints the A-007 message. |
| `src/layout.rs` | Pure ring geometry: 480×480 logical ring, six capsule centres (12 o'clock, clockwise), per-monitor DPI scaling, cursor-centred placement, work-area clamp. 10 Linux unit tests. |
| `src/win/interop.rs` | Launcher-window Win32 wrappers (the `hook`/`tray` modules carry their own documented `unsafe` sites): cursor/monitor/work-area/DPI queries, `EnumDisplayMonitors` order → GPUI display index, `HWND` from `raw-window-handle`, `WS_EX_TOOLWINDOW` + `HWND_TOPMOST` + DWM no-round-corners, `SetForegroundWindow` + one `AttachThreadInput` retry, focus restore, show/hide, Start-menu mask key injection, working set and focus checks. |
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
- **Known gpui limitations to weigh in the decision**: no public show/hide, no
  skip-taskbar/topmost API, `HasDisplayHandle` is `unimplemented!()` on Windows,
  no platform accessibility (acceptable per U-014 for v0.1), pre-1.0 API churn.

### A-007 evidence and remaining checks

| Criterion | State |
| --- | --- |
| 1. Build | **Pass.** Linux cross-build linked and a Windows exe ran on 24H2. |
| 2. Window | No visible issue reported. Check transparency, styles and multi-monitor placement at each DPI and work-area edge. |
| 3. Clicks | Both close paths logged. Verify whether the underlying app receives each click. |
| 4. Focus | 105/124, best 55. Retest over Start and run 100 consecutive opens. Verify input destination and failure toast separately. |
| 5. Triggers / tray | WinTap, WinSearch and tray logged. Recheck X-011 and test Alt+Space. |
| 6. Performance | Repeat trigger to first frame and capture RSS after five minutes hidden per [TESTING §6](../../../docs/TESTING.md#6-性能检查) before revisiting Q-005. |

### Not implemented / deliberately stubbed

- `ITaskbarList::DeleteTab` (unnecessary with `WS_EX_TOOLWINDOW`).
- Layered-window transparency fallback (only if needed).
- Full application single-instance forwarding, settings and search input.
- Fullscreen suppression currently checks the shell's Direct3D signal. Verify
  video, borderless games, IME, UAC and RDP separately on real hardware.
- Test verification of these changes is pending on Windows. The December smoke
  test above covers the earlier executable only.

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
