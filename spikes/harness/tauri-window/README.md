# tauri-window spike (Phase 1b, Windows 11 24H2)

This stub is needed only if A-001 remains in effect after the A-007 decision.
Use the selected stack for [round two](../../../docs/DEVELOPMENT.md#15-phase-1-检查清单).
A switch from the GPUI probe to Tauri requires new window and focus measurements.

Throwaway experiment. Answers: can a transparent, ring-sized, topmost Tauri
window place at the cursor, clamp to the work area, handle per-monitor DPI,
restore focus (or fail visibly), and swallow inside / pass outside clicks?

- Timebox: 3 working days. One log page per day (`LOG-TEMPLATE.md` → `../../logs/`).
- Pass/fail criteria: `docs/ROADMAP.md` §1.2 and `docs/DEVELOPMENT.md` §15 Window.
- Memory baseline must include WebView2 child processes (docs/TESTING.md §6).
- Run on Windows only. On Linux this binary prints a notice.

Do not productize. Record an explicit pass/fail decision per Q-009.
