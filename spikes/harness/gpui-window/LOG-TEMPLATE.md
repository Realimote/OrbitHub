# Phase 1b log — gpui-window (1.1 / 1.2)

> One page per day (Q-009). Daily pages are gitignored (`spikes/logs/`); the
> maintainer chose GPUI under A-007. Copy this template to
> `spikes/logs/gpui-window-YYYY-MM-DD.md`.

## Day / date / machine

- Build ID and recording reference (reuse in the 1.1 log):
- Date:
- Build host: Arch Linux (cargo-xwin cross-compile) / CI windows-latest
- Run host: Windows 11 24H2 (build ____), real machine / VM (reference only)
- gpui version: 0.2.2 ; windows crate: ____ ; rustc: ____

## What was tried

-

## Criteria results (observable)

| # | Criterion | Result | Evidence (screenshot / recording / number) |
|---|-----------|--------|--------------------------------------------|
| 1 | Build → runnable exe | ☐ pass ☐ fail | |
| 2 | Transparent/borderless/ring-sized/top/skip-taskbar; cursor monitor; per-monitor DPI; clamp | ☐ pass ☐ fail | |
| 3 | Inside-swallow / outside-pass click | ☐ pass ☐ fail | |
| 4 | Focus 100/100; retry once; fail→no show+toast; return on close | ☐ pass ☐ fail | ___ focused / 100 attempts, ___ missed, ___ stuck keys. Return warnings and actual input destination ___ |
| 5 | Bare Win/Win+S via platform-logic; tray; Alt+Space fallback | ☐ pass ☐ fail | |
| 6 | Idle memory ____ MB; hotkey→visible p50 ____ / p95 ____ ms | ☐ measured | |

## Shared checks with 1.1

- [ ] Record `hook_focus`, `consecutive`, frame sample count and observed missed presses. Convert microseconds to milliseconds.
- [ ] Record immediate, delayed, skipped and unconfirmed returns. Check where typing goes after close.
- [ ] Test Esc startup, crash recovery, pause and explicit enable. Confirm tray and Alt+Space work while disabled.
- [ ] Check refresh on show, unlock, display change and resume. Confirm no automatic re-enable while paused.
- [ ] Verify Quit, cancelled logoff, actual logoff, shutdown and restart. Record marker failures.
- [ ] After five hidden minutes, capture `idle_rss_median_bytes` and the three samples.

## Blockers / surprises

- [ ] After Esc, bare Win and inside clicks, record any restore warning and where the next keystroke lands without another click.
- [ ] Test left/right Win individually and together, Shift before Win+S, and Win released before a repeating S.
- [ ] With an elevated app in front, record rejected or partial Start-mask injection, physical key delivery, and whether Start flashes.
- [ ] Hold a chord across the 60 s refresh. Check for duplicate triggers, leaked releases, and fallback after a refresh failure.
- [ ] Verify keyboard focus 100/100, no visible flash on rejection, and focus return on Esc. Outside clicks should leave focus with the clicked app.
- [ ] Restart Explorer. Check that one tray icon returns and both the tray menu and Alt+Space can still open the launcher.

- [ ] In fullscreen games, open Start/Search and immediately press Win or Win+S again. Repeat after two seconds. Record pass-through, Alt+Space registration, return to game and ordinary desktop recovery.

## Decision (maintainer, Q-009)

- Hook (1.1) verdict, evidence, remaining risks and fallback
- Window (1.2) verdict, evidence, remaining risks and fallback
- P0/P1 disposition and reasons for any deferral
