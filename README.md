<img src="docs/assets/orbit-hub.svg" width="96" height="96" alt="Orbit Hub icon">

# Orbit Hub (环聚)

**A radial launcher for Windows 11 — press Win, orbit to what you need.**

[Design decisions](DECISIONS.md) · [Architecture](docs/ARCHITECTURE.md) · [UX](docs/UX.md) · [Roadmap](docs/ROADMAP.md) · [中文 README](README.zh.md)

> **Phase 1b-0 is in progress.** The GPUI window prototype ran on Windows 11 24H2. The probe acquired focus on 105 of 124 hotkey attempts. Retest with Start open. The Orbit Hub app scaffold is still pending.

**AI coding agents:** start with [`AGENTS.md`](AGENTS.md), then [`DECISIONS.md`](DECISIONS.md).

## Why another launcher?

Most Windows launchers are list-first: type, fuzzy-match, Enter. Orbit Hub keeps that mode, but adds a **ring-first** mode that is faster with a mouse:

- **Bare Win** opens the six-capsule ring: Files, Websites, Applications, Terminal, Search, Settings.
- **Win+S** jumps straight into the Search overlay.
- **Ring / List** are two renderers over the same backend. The List mode is KRunner-like (v0.2); the Ring mode is the signature view.
- Apps, folders, websites, terminals, and systems settings all live in one curated model.
- File search uses **Everything → Listary → Explorer**; no bundled NTFS index.
- Bilingual (简体中文 / English), portable mode, per-item UAC, local-only logs.

## Preview

**App icon** · [SVG source](docs/assets/orbit-hub.svg) · [Windows ICO, 11 sizes](docs/assets/orbit-hub.ico)

### Windows runtime architecture

[![Orbit Hub Windows runtime architecture](docs/assets/orbit-hub-runtime.png)](docs/diagrams/orbit-hub-runtime.html)

### Ring / search state machine

[![Orbit Hub ring and search state machine](docs/assets/orbit-hub-state.png)](docs/diagrams/orbit-hub-state.html)

Both diagrams are standalone, interactive HTML: zoom, search, light/dark, and export.

## v1 (≡ v0.1.0) scope (planned)

- Six fixed top-level capsules; names and icons editable, order/count locked.
- Ring mode: static six, cursor-centered, hover/click, 1–6, sub-ring rotation, Esc/Backspace/right-click back.
- Search overlay: Apps / Files / Websites / Web, keyboard and mouse actions.
- Launch: apps (.lnk, .exe, UWP), folders, URLs, terminal (cmd / PowerShell, normal/admin).
- File search providers: Everything (IPC only) → Listary 7 (HTTP) → Explorer `search-ms:`.
- Settings: General, Files, Websites, Applications, Terminal, Search, HotKeys, Appearance (minimal), About (minimal).
- Config: versioned JSON, hot reload, import/export, portable mode.
- Windows 11, x64, NSIS per-user installer + portable ZIP.
- Simplified Chinese and English, switchable at runtime.

## Not in v1

Android, plugin system, AI/web search, clipboard history, window switcher, cloud sync, Microsoft Store, auto-update, touch gestures, third-party layout themes, Windows Search, Steam/Epic indexing, drag-to-ring, recent items / search history / pinning, List theme (v0.2), desktop blur (v0.2), Everything HTTP.

See [DECISIONS.md](DECISIONS.md) and [docs/ROADMAP.md](docs/ROADMAP.md) for the full boundary and the v0.2 backlog.

## Stack (planned)

| Layer | Choice |
|---|---|
| Shell | Tauri 2 |
| Frontend | React + TypeScript + Vite + Tailwind + Motion + Zustand |
| IPC types | `tauri-specta` |
| Backend | Rust (`windows` crate, serde, tokio, notify, reqwest, tracing) |
| Target | Windows 11 23H2+ (24H2 / 25H2 tested), x64 |
| Packaging | NSIS per-user + portable ZIP |

The frontend never calls Win32 directly. All Windows work lives behind typed Tauri commands and events. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Documentation

| Document | What it covers |
|---|---|
| [DECISIONS.md](DECISIONS.md) | Locked v1 decisions, accepted defaults, v0.2 backlog |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Project development process, phases, AI workflow, definition of done |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Runtime model, modules, IPC, trust boundaries, failure modes |
| [docs/UX.md](docs/UX.md) | Six capsules, ring/list behavior, search overlay, settings IA, motion |
| [docs/DATA-MODEL.md](docs/DATA-MODEL.md) | Config schema, item types, paths, validation, migration |
| [docs/SEARCH.md](docs/SEARCH.md) | App index, providers, ranking, result actions, diagnostics |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Phase 0 → v0.1 → v0.2 → Android |
| [docs/TESTING.md](docs/TESTING.md) | Test pyramid, Windows manual matrix, CI gates |
| [docs/RELEASE.md](docs/RELEASE.md) | Versioning, installers, signing, updater |
| [docs/SECURITY.md](docs/SECURITY.md) | Threat model, hook safety, elevation, config execution |
| [docs/GLOSSARY.md](docs/GLOSSARY.md) | Capsule, item, ring, provider, safe mode, token theme |
| [docs/diagrams/](docs/diagrams/) | Archify JSON sources + generated interactive HTML for the two diagrams |

> Detailed docs are currently Chinese-first. English translations will follow before the public launch.

## Repository layout (planned)

```text
.
├── AGENTS.md                  # AI coding agent instructions
├── DECISIONS.md               # locked product decisions
├── README.md / README.zh.md
├── docs/
│   ├── ARCHITECTURE.md
│   ├── DEVELOPMENT.md
│   ├── UX.md
│   ├── DATA-MODEL.md
│   ├── SEARCH.md
│   ├── ROADMAP.md
│   ├── TESTING.md
│   ├── RELEASE.md
│   ├── SECURITY.md
│   ├── GLOSSARY.md
│   ├── assets/
│   └── diagrams/              # Archify JSON sources + generated HTML
├── docx/                      # exported Word/PDF documents
├── spikes/                    # Phase 1a prep: core pure logic + Windows harness stubs
└── src/ + src-tauri/          # created in the scaffold phase
```

## Development status

- **Phase 0 — design/docs:** complete (2026-10-26 review closed, 32 issues).
- **Phase 1a — Linux spike prep:** complete. Platform-independent pure logic + 217 hermetic unit tests in the `spikes/` Cargo workspace (hook classifier, session-lock, CommandLineBuilder, config schema, ranking, provider framing); Windows harness skeletons + log templates ready. Not the app scaffold.
- **Phase 1b-0 — GPUI evaluation (A-007).** The maintainer reported no visible problems in the [2026-12-16 smoke test](spikes/harness/gpui-window/README.md#windows-11-24h2-smoke-test-2026-12-16). The log recorded four focus return warnings across 26 closes. Tauri remains the selected stack under A-001 pending full verification and the maintainer’s decision.
- **Phase 1b — Windows verification.** The [hotkey run](spikes/harness/gpui-window/README.md#windows-11-24h2-hotkey-run-2026-12-16) peaked at 55 consecutive successes. Retest Start and 100 consecutive activations before [validating the chosen stack and providers](docs/DEVELOPMENT.md#15-phase-1-检查清单).
- **Phase 2 — scaffold:** Tauri/React app, CI, config, i18n, tray (after 1b closes; lift `spikes/core/*` into `src-tauri/`).
- **Phase 3 — v0.1:** ring, search, providers, settings, terminal (List in v0.2).
- **Phase 4 — hardening:** performance, accessibility, installer, portable build.

There is deliberately no `package.json` or `src-tauri/` yet. `spikes/` holds Phase 1 prep code only; do not run app build commands until the scaffold lands. Development is Linux-only (A-004): the Windows exe is cross-compiled with `cargo-xwin` or built in CI (`windows-latest`); Windows 11 24H2 is a runtime/manual-test target with no toolchain.

## License and contributions

MIT. **No external pull requests before v0.1.0.** Issues and design feedback are welcome. After v0.1.0, contributions will require the process in [CONTRIBUTING.md](CONTRIBUTING.md).

## Acknowledgements

Inspired by the Orbit Launcher in [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri) (Niri + Noctalia V5). Orbit Hub is an independent Windows project, not affiliated with NyxNiri. Built with Tauri, React, and Rust.
