# Changelog

All notable changes to Orbit Hub are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Initial design and decision set for the Windows 11 v1.
- `DECISIONS.md` — locked v1 decisions, accepted defaults, v0.2 backlog.
- `AGENTS.md` — AI coding agent operating manual.
- `README.md` and `README.zh.md` — bilingual project overview.
- `docs/` — architecture, UX, data model, search, development, roadmap,
  testing, release, security, and glossary.
- `docs/diagrams/orbit-hub-runtime.html` — interactive Windows runtime architecture diagram.
- `docs/diagrams/orbit-hub-state.html` — interactive ring/search state machine diagram.
- `docs/diagrams/` — Archify JSON sources + generated interactive HTML for both diagrams.
- `docs/assets/` — diagram previews used by the READMEs.
- Orbit Hub app icon in [SVG](docs/assets/orbit-hub.svg) and [Windows ICO](docs/assets/orbit-hub.ico) formats, with 11 transparent ICO sizes from 16 to 256 px.
- `docx/` — reserved directory for exported Word/PDF documents.
- `spikes/` — Phase 1a Cargo workspace: platform-independent pure-logic crates
  (`core/platform-logic`, `core/data-logic`, `core/provider-logic`) with hermetic
  Linux unit tests, plus three Windows spike harness stubs + log templates.
  Prep code only; not the Tauri app scaffold.
- `spikes/harness/gpui-window/` — Phase 1b-0 stack-decision spike (A-007 GPUI
  candidate): a minimal GPUI ring window (transparent/borderless/topmost/skip-taskbar,
  cursor positioning + per-monitor DPI + work-area clamp, inside-swallow/outside-pass
  clicks, focus acquire/retry/restore, bare Win/Win+S hook reusing `platform-logic`,
  tray + Alt+Space). `cfg(windows)`-gated so the Linux workspace stays green
  (227 tests = 217 core + 10 layout). Cross-compiles from Linux to a Windows PE32+
  exe via `cargo-xwin`. Windows-only behavior is implemented, pending real-Windows
  verification; A-001 stays Tauri.
- `.github/workflows/windows-build.yml` — CI: Phase 1a core tests on `ubuntu-latest`
  and the `gpui-window` Windows exe on `windows-latest` (artifact upload). Prepared
  ahead of the first push (no git remote yet).

### Changed

- 2026-10-26 design review: closed DI-01..DI-27 and added N1..N5
  (DI-28..DI-32); decisions amended in `DECISIONS.md`.
- v1 is now defined as v0.1.0; the PR gate is v0.1.0.
- v0.1.0 scope narrowed to the Ring slice: the List theme, desktop blur,
  favicon `<link>` parsing, per-item drag ordering, and the standalone
  diagnostics page moved to v0.2.
- Window model: ring-sized launcher; clicks inside the transparent window are
  swallowed and close it, clicks outside pass through. Focus failure does not
  show a focusless window.
- Hook self-heal every 60s; clean-exit marker on shutdown/logoff; session lock
  records session id and boot time.
- Everything is IPC-only; the HTTP server fallback was removed.
- Data model: `name: string | null`, `origin` on app items, unified icon
  objects, path existence is a warning instead of a hard error.
- Performance budget is a soft target with a tripwire; measurement includes
  WebView2 child processes and uses p50/p95.
- Search: `Ctrl+Shift+C` copies the result path; `Ctrl+C` stays native.
- 2026-11-22 repo tidy: relocated the two generated diagram HTML files from the
  repo root into `docs/diagrams/` (content unchanged); Q-008 amended. The empty
  `docx/` placeholder is kept. Review-issue count corrected to 32 (27 + N1..N5).
- 2026-11-22 roadmap: Phase 1 split into 1a (Linux spike prep in `spikes/`,
  platform-independent pure logic + hermetic tests) and 1b (Windows 11 24H2
  spikes, 3/3/2-day timebox). Q-009 execution refinement; the scaffold gate and
  timebox are unchanged. AGENTS/ROADMAP/DEVELOPMENT/READMEs updated.
- 2026-11-22 development workflow (A-004 revised): all development on Linux;
  Windows exe via `cargo-xwin` cross-compilation or CI `windows-latest`;
  Windows 11 24H2 is a runtime/manual-test target only (no toolchain). Optional
  VM smoke is reference-only and never substitutes for real-machine verification.
- 2026-11-22 stack proposal (A-007, pending-spike): evaluate Rust + GPUI (single
  Rust binary, no WebView2) as a candidate replacement for the A-001 frontend
  layer. A-001 stays locked to Tauri until the 1b-0 decision spike passes its
  criteria and the maintainer declares it. Win32 backend logic and the 217
  `spikes/core` tests are stack-independent. Phase 1b-0 added (~2 days, before 1.2).

### Notes

- No application code, scaffold, or release exists yet.
- v0.1.0 is Windows 11 only. Android is a separate future repository/stack.
- MIT license; no external pull requests before v0.1.0.
