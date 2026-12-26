# Changelog

All notable changes to Orbit Hub are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.3.0-alpha] — Phase 4A candidate

- Use warm paper, celadon and dark ink surfaces across the ring, search, settings and tray. Cinnabar dots mark the pointer and selected result.
- Draw the ring from the top and carry the selection arc between shortcuts. Reduced motion keeps all cues static.
- Separate Win and Win+S latency, missing frames, native key presses and interrupted runs in the local smoke report.
- Choose a writable per-user installation folder. Upgrades reuse the registered path and uninstall preserves user settings.
- Keep the ring and shorter, icon-labeled settings capsules anchored as the panel changes size. Show the panel on the chosen side from its first preview.
- Reorder capsules by dragging into a wider target area or pressing Ctrl + Up/Down.
- Slide and fade the settings panel, keep the selected capsule raised and return to the same main ring when editing ends. Reduced motion skips the transitions.
- Navigate settings by row and column with the arrow keys, use Home and End within a row and restore focus per capsule during editing.
- Keep dragged capsules visible beyond the launcher edges. Release outside to cancel. Enlarge the subring back target without changing the icon.
- Shorten the search bar and results by 8% and the tray menu's base width by 15%. Validate the target before executing a search menu action.
- Record the first visible file result paint and summarize local Phase 4 logs by run.
- Double-click a main capsule to edit its subring. Select empty-search categories with the arrow keys or Tab. Keyboard focus follows reordered settings items.
- Keep pending orders on blank clicks, require an explicit choice to resolve conflicts, and separate write retries from overwrite requests.
- Protect navigation, editing and text shortcuts from conflicting global bindings. Existing conflicting bindings remain visible for correction.
- Use numbered keycaps for visible positions on both rings. Manual test packages now follow the acceptance phase.

## [0.2.0-alpha] — Phase 4A preview

Phase 3D development is complete. Windows 11 24H2 acceptance remains open.

### Added

- Game mode with a persistent tray toggle, automatic fullscreen detection and a saved list of game executables.
- App selection from the local index and Monet colors from local Wallpaper Engine previews.
- Separate website pickers for Firefox HTML exports and local Edge, Chrome, Brave and Vivaldi profiles. The local picker explicitly excludes Firefox.
- The compact tray menu follows the app theme, with rounded highlights and a small corner preference for Windows 11. Liquid Glass now covers center controls and search, with 25% lower material opacity than the previous build.

- Interactive ring and subrings, shortcut editing, launch actions, long-label scrolling, Monet wallpaper colors and experimental Liquid Glass.
- Grouped search with pinyin initials, Everything IPC, Listary, File Explorer fallback and cached site icons.
- Unsigned NSIS installer, portable ZIP, SHA256 checksums and a [Windows acceptance checklist](docs/PHASE-3D-SMOKE.md).

- Phase 2 Rust + GPUI application with a static ring, read-only settings,
  bilingual catalogs, theme tokens, startup configuration, tray and single-instance routing.
- [Phase 1b closeout](docs/PHASE-1-CLOSEOUT.md) and [portable smoke test](docs/PHASE-2-SMOKE.md).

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
- Orbit Hub app icon in [SVG](docs/assets/orbit-hub.svg) and [Windows ICO](docs/assets/orbit-hub.ico) formats, with 11 dark-background ICO sizes from 16 to 256 px.
- Root Cargo workspace with the three pure logic crates in `src/backend/` and regression tools in `spikes/harness/`.
- `spikes/harness/gpui-window/` — GPUI window, Win and Win+S routing, tray,
  Alt+Space fallback, focus diagnostics and optional fullscreen game mode.
- Linux workspace checks and native Windows builds for OrbitHub and gpui-window.

### Changed

- Updated the About link and maintainer instructions for [Realimote/OrbitHub](https://github.com/Realimote/OrbitHub).
- Documented [Phase 4 acceptance criteria](docs/ROADMAP.md#phase-4--加固) and provisional v0.2 priorities.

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
- Performance checks record single-process idle working set and first-frame
  callback p50/p95 against the soft targets in Q-005.
- Search: `Ctrl+Shift+C` copies the result path; `Ctrl+C` stays native.
- 2026-11-22 repo tidy: relocated the two generated diagram HTML files from the
  repo root into `docs/diagrams/` (content unchanged).
- Consolidated current decisions under their original IDs and removed the unused Word/PDF placeholder directory.
- 2026-11-22 roadmap: Phase 1 split into 1a (Linux spike prep in `spikes/`,
  platform-independent pure logic + hermetic tests) and 1b (Windows 11 24H2
  spikes, 3/3/2-day timebox). Q-009 execution refinement; the scaffold gate and
  timebox are unchanged. AGENTS/ROADMAP/DEVELOPMENT/READMEs updated.
- 2026-11-22 development workflow (A-004 revised): all development on Linux;
  Windows exe via `cargo-xwin` cross-compilation or CI `windows-latest`;
  Windows 11 24H2 is a runtime/manual-test target only (no toolchain). Optional
  VM smoke is reference-only and never substitutes for real-machine verification.
- On 2026-12-16 the maintainer selected Rust + GPUI 0.2.2 for Windows (A-007,
  replacing A-001). The Phase 2 program reuses the window and hook controller.

### Fixed

- Explorer retries a path error once using the same scope. The maintainer confirmed one window with search results on Windows 11 24H2.

- The window probe keeps launcher shortcuts disabled when fullscreen games
  yield to native Start or Search. Six protected handoffs had no logged activations. Timing checks remain open.

### Notes

- No release has been published.
- v0.1.0 is Windows 11 only. Android is a separate future repository/stack.
- MIT license; no external pull requests before v0.1.0.
