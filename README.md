<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/orbit-hub-dark.svg">
  <img src="docs/assets/orbit-hub-light.svg" width="96" height="96" alt="Orbit Hub icon">
</picture>

# Orbit Hub (环聚)

**A radial launcher for Windows 11 — press Win, orbit to what you need.**

[Design decisions](DECISIONS.md) · [Architecture](docs/ARCHITECTURE.md) · [UX](docs/UX.md) · [Roadmap](docs/ROADMAP.md) · [中文 README](README.zh.md)

[Realimote/OrbitHub](https://github.com/Realimote/OrbitHub) · [GitHub Actions](https://github.com/Realimote/OrbitHub/actions) · [Release plan](docs/ROADMAP.md#phase-4--加固)

> **[Phase 4A](docs/PHASE-4A.md) is underway.** Search apps, files and saved sites from the ring. The web action requires an explicit selection. Per-user and portable builds are unsigned development artifacts. Windows 11 verification is pending.

[Four prototype states](docs/assets/ring-phase3a.svg) · [Windows smoke test](docs/PHASE-3D-SMOKE.md)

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

## Stack (A-007)

| Layer | Choice |
|---|---|
| Process | Single non-elevated Rust executable |
| UI | GPUI 0.2.2 |
| Internal API | Typed Rust commands and events |
| Backend | Rust (`windows` crate, serde, tokio, notify, reqwest, tracing) |
| Target | Windows 11 23H2+ (24H2 / 25H2 tested), x64 |
| Packaging | NSIS per-user + portable ZIP |

The frontend never calls Win32 directly. All Windows work lives behind typed Rust commands and events. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Documentation

| Document | What it covers |
|---|---|
| [DECISIONS.md](DECISIONS.md) | Locked v1 decisions, accepted defaults, v0.2 backlog |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Project development process, phases, AI workflow, definition of done |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Runtime model, modules, internal API, trust boundaries, failure modes |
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

## Repository layout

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
├── scripts/                   # Windows cross-builds, smoke and release packaging
├── spikes/                    # Windows regression probes
└── src/                       # Orbit Hub and pure logic in backend/
```

## Development status

- **Phase 0 — design/docs:** complete (2026-10-26 review closed, 32 issues).
- **Phase 1 closed on 2026-12-18.** The maintainer confirmed that Explorer opened once with results. The [handoff](docs/PHASE-1-CLOSEOUT.md) tracks remaining checks and reasons for deferral.
- **Phase 2 verification continues.** The [config build](docs/PHASE-2-SMOKE.md) acquired focus 10/10 times. The 100-trigger run, recovery and performance checks remain open.
- **Phase 3D has merged.** Next, verify search, launch and packaging with the [Windows 11 24H2 checklist](docs/PHASE-3D-SMOKE.md).
- **[Phase 4](docs/ROADMAP.md#phase-4--加固)** covers native acceptance, performance measurement, UI refinement, recovery testing and release candidate validation.
- **[v0.2 candidates](docs/ROADMAP.md#v02--backlog)** include the List layout, local backdrop blur and signed updates. Priorities are provisional.

Run `cargo test --locked --workspace` at the repository root. On Linux, use `python3 scripts/build-linux.py` and then `python3 scripts/package-smoke.py` for the portable smoke build. See the [toolchain and commands](docs/DEVELOPMENT.md#8-验证命令). Windows 11 24H2 is the manual runtime target.

[Maintainer guide to pushing a branch and running CI](docs/DEVELOPMENT.md#推送到-github)

## License and contributions

MIT. **No external pull requests before v0.1.0.** Issues and design feedback are welcome. After v0.1.0, contributions will require the process in [CONTRIBUTING.md](CONTRIBUTING.md).

## Acknowledgements

Inspired by the Orbit Launcher in [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri) (Niri + Noctalia V5). Orbit Hub is an independent Windows project, not affiliated with NyxNiri. Built with Rust and GPUI.
