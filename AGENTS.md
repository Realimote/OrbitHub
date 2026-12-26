# AGENTS.md — Orbit Hub

Operating manual for AI coding agents working on Orbit Hub. Read this before you edit anything.

On Windows the filename is case-insensitive: `AGENTS.md` and `agents.md` refer to the same file. The canonical spelling is `AGENTS.md`; do not create a second copy.

---

## 1. Read first

In this order:

1. [`DECISIONS.md`](DECISIONS.md) — locked v1 (≡ v0.1.0) product decisions.
2. [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — runtime, modules, in-process interfaces, trust boundaries.
3. [`docs/UX.md`](docs/UX.md) — six capsules, radial navigation, search results, settings.
4. [`docs/DATA-MODEL.md`](docs/DATA-MODEL.md) — config schema and validation.
5. [`docs/SEARCH.md`](docs/SEARCH.md) — app index, providers, ranking.
6. [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) — phases, workflow, definition of done.
7. [`README.md`](README.md) / [`README.zh.md`](README.zh.md).

If a task conflicts with a locked decision, **stop and ask**; do not silently redesign.

---

## 2. Project snapshot

- Product: **Orbit Hub (环聚)**, a Windows 11 launcher with a radial ring and grouped search results.
- Repository: [Realimote/OrbitHub](https://github.com/Realimote/OrbitHub).
- Status: Phase 3D development is closed. [Phase 4A](docs/PHASE-4A.md) is verifying the v0.3.0-alpha preview against the existing v1 scope.
- Target: Windows 11 23H2+ (24H2 acceptance pending), x64.
- Stack (A-007 locked, supersedes A-001): one non-elevated Rust binary using GPUI 0.2.2 and typed in-process Rust commands and events. Backend uses `windows`, serde, tokio, notify, reqwest and tracing.
- Development packaging: NSIS per-user + portable ZIP, unsigned, SHA256, updater in v0.2.
- License: MIT. **No external PRs before v0.1.0.**

The root Cargo workspace builds `orbit-hub` and keeps regression probes under `spikes/harness/`. Verify build commands against Cargo.toml. **Development is Linux-only (A-004, 2026-11-22):** build the Windows exe via `cargo-xwin` cross-compilation or CI `windows-latest`; Windows 11 24H2 is a runtime/manual-test target with no toolchain. A Linux/VM build is never Windows behavior verification.

---

## 3. Non-negotiable decisions

Do not change these without a new entry in `DECISIONS.md`:

- **Single non-elevated process.** Admin actions go through per-item `ShellExecuteEx` `runas`; never elevate the whole app silently or via a scheduled task.
- **Bare Win / Win+S are hook triggers.** They are toggles, not arbitrary rebindable bare keys; they are **degradable accelerators**, not guarantees. A safe fallback must always exist: `Alt+Space` (best-effort) and the tray "Show launcher". When the hook or hotkey fails, degrade visibly — never leave a window that cannot take keyboard focus.
- **Hook callback never blocks.** The low-level keyboard hook runs on its own thread and only enqueues work. It must not touch UI, disk, network, or config. Re-install the hook every 60s and after unlock/show/resume.
- **Crash safety.** A session lock detects abnormal exits; Win takeover is disabled for that session and can be re-enabled by the user. Graceful shutdown/logoff/update-restart must write a clean-exit marker before removing the lock.
- **Frontend never calls Win32.** All platform work goes through typed Rust commands/events.
- **Config is JSON with `schemaVersion`.** Validate, keep the last good copy, migrate before loading. No ad-hoc config files.
- **No telemetry, no crash uploads.** Local rolling logs only.
- **No silent network.** Local search never goes to the network. Web search/browser opens only when the user chooses the Web row. Favicons may be fetched only on add/refresh and can be disabled.
- **No third-party layout code.** v1 themes are built-in layouts + token themes. No arbitrary JS/XAML/plugin execution.
- **No automatic start of third-party apps.** Never launch Everything/Listary on your own.
- **Windows Search is out of v1.** Do not implement a Windows Search provider unless `DECISIONS.md` changes.
- **MIT + no external PRs before v0.1.0.** Do not add a CLA, change the license, or open contribution gates without approval.
- **No full-screen overlay, desktop blur, or Everything HTTP.** The ring-sized launcher expands to one side for inline editing. Inside transparent clicks are swallowed and outside clicks pass through. Everything is IPC-only. Do not guide users to enable its HTTP server.
- **Scope is v0.1 only.** Do not implement v0.2 items opportunistically.

---

## 4. Planned repository layout

```text
src/
  main.rs
  backend/               platform-logic, data-logic, provider-logic (pure, Linux-tested)
  ui/                    GPUI launcher, search, settings
  theme/                 tokens and built-in layouts
  i18n/                  zh-CN.json, en-US.json
  commands/              typed requests, responses and events
  platform/              hotkey, window, launch, shell, icons
  search/                providers, ranking, cancellation
  catalog/               Start Menu, UWP, App Paths
  config/                load/save/migrate/validate
  state/                 session lock, tray, single instance
docs/                    design and process docs
docs/diagrams/           Archify JSON sources + generated interactive HTML
docs/assets/             application icons, ring illustration and diagram previews
spikes/                  Regression probes
  harness/               gpui-window (including Win hook), provider-icon
```

Do not create a second app or a local HTTP server. The architecture is one Rust process with typed in-process interfaces.

---

## 5. Commands

Run from the repository root. Test pure logic on Linux. Verify native behavior on Windows 11 24H2. See [DEVELOPMENT §8](docs/DEVELOPMENT.md#8-验证命令) for prerequisites.

```bash
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
# With Python 3.11+ and NSIS 3
python3 scripts/package-release.py
```

For probe regressions, build with `python3 spikes/harness/gpui-window/build-linux.py` and `cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon`. CI builds OrbitHub and gpui-window for Windows.

---

## 6. Working agreement

For every task:

1. **Restate the task** in one or two sentences and list the files you expect to touch.
2. **Check `DECISIONS.md`** for constraints. If the task conflicts, stop.
3. **Make the smallest coherent change.** One concern per change; no drive-by refactors.
4. **Add or update tests** for logic. Windows-only behavior needs a manual checklist entry.
5. **Run the relevant verification commands.** Report exact commands and results.
6. **Update docs** when behavior, config, interfaces, or UI changes.
7. **Self-review the diff** for accidental scope, secrets, and dead code.

Do not:

- rewrite unrelated files to “clean up”;
- add dependencies without a concrete reason;
- add a plugin system, telemetry, or a cloud service;
- commit `.archify/`, `node_modules/`, `target/`, `dist/`, logs, or secrets;
- run destructive git commands (`reset --hard`, `clean -fdx`, force-push) without explicit approval.

---

## 7. Code standards

### GPUI views

- Keep view state typed and testable. Use backend commands for platform work.
- All user-facing strings go through i18n catalogs.
- Use shared theme tokens for colors, radii and shadows.
- Keep capsules stationary in browse mode and number shortcuts tied to visible slots. Allow internal reordering in edit mode. Disable idle highlights and stagger for reduced motion.
- Treat untrusted strings as text. URLs are http/https only in v1.

### Rust

- `cargo fmt` and `clippy -D warnings` clean.
- Use `thiserror` for typed errors and `tracing` for logs. Avoid `unwrap`/`expect` on user or OS input.
- Never block the UI thread or the hook callback. Use channels/tasks.
- Validate paths and URLs before launching. Use `ShellExecuteExW` for elevation; build command lines through a single tested `CommandLineBuilder` (argv escaping + cmd metacharacters); never interpolate user input into a command string.
- Keep COM/Win32 code in `src/platform/` and wrap it in safe interfaces.
- Config writes are atomic (temp file + rename) and keep a backup before migration.

### Data and interfaces

- Share typed Rust requests, responses and events across views and services.
- Config changes emit a `config-changed` event; the frontend never writes the file directly.
- Item IDs are stable UUIDs; category IDs are fixed (`files`, `websites`, `applications`, `terminal`, `search`, `settings`).
- No secrets in config. No arbitrary scripts beyond explicit terminal/application items.

### Security

- The app runs non-elevated. Admin items prompt UAC every time; no silent elevation.
- No auto-start of third-party apps; no background network calls except explicit favicon fetch and user-triggered browser.
- Local logs must not contain full command lines with secrets; redact when needed.
- Themes/config are data, not code. Do not add eval, dynamic import of user files, or remote scripts.

---

## 8. Windows-specific verification

Before calling a Windows feature done, test on 24H2:

- Bare Win tap opens/closes the ring; Win+S opens Search; Alt+Space fallback works. A hotkey conflict surfaces a setting error, not a silent rebind.
- Win+E / Win+L / Win+Tab / Win+Shift+S still behave; no stuck Win key.
- Focus acquisition succeeds 100/100; on failure the launcher does not show (toast), never a focusless window.
- Click semantics: inside the transparent window area swallows and closes; outside passes through.
- IME composition does not trigger search or execute on candidate confirmation.
- Check fullscreen game/video policy, repeated Win and Win+S while native Start/Search is open, return to game and recovery in ordinary apps.
- Multi-monitor: cursor monitor, per-monitor DPI, clamp near edges/taskbar.
- UAC on and off: admin terminal/app items; non-elevated launcher; focus return.
- Explorer restart, lock screen, sleep/resume, RDP: no crash loop; safe mode works.
- Graceful shutdown/logoff/reboot does not trigger safe mode; 60s hook re-install works.
- Everything running/not running/elevated; Listary API enabled/disabled; no provider.

If you cannot test on Windows, say so explicitly and leave a manual checklist item. Do not claim Windows behavior from a Linux build.

---

## 9. Forbidden v1 scope

Do not implement, even if it seems easy:

- Android client, plugin system, marketplace, cloud sync;
- AI assistant, web search in the background, clipboard history, window switcher;
- Windows Search / SystemIndex provider;
- external drag-and-drop onto the ring or dragging to launch an item;
- recent items, search history, pinning;
- third-party layout themes or arbitrary theme code;
- List theme and its screen-reader escape hatch (v0.2);
- desktop blur / Acrylic backdrop (v0.2);
- full-screen overlay, or swallowing clicks outside the launcher window;
- Everything HTTP server fallback;
- favicon `<link rel="icon">` parsing (v0.2);
- auto-update, code signing, Microsoft Store;
- touch gestures;
- Steam/Epic library indexing;
- automatic startup of Everything/Listary.

Put new ideas in `docs/ROADMAP.md` under v0.2+; do not add them to v0.1.

---

## 10. Definition of done

A task is done only when:

- The acceptance criteria in the issue/doc are met.
- Relevant Rust tests, `cargo fmt` and `clippy` pass.
- Windows manual smoke is recorded for native behavior.
- Performance is measured per `docs/TESTING.md` §6 (single-process working set, p50/p95); if over the soft target, the variance is recorded in `DECISIONS.md` Q-005.
- Every `pending-spike` item has an observable pass criterion and a product shape for failure.
- Docs updated: `DECISIONS.md` for decisions, `docs/UX.md` for interaction, `docs/DATA-MODEL.md` for schema, `docs/ARCHITECTURE.md` for modules/interfaces.
- No new warnings, no secrets, no telemetry, no v0.2 scope.
- Commit message follows Conventional Commits.

---

## 11. Current phase and next steps

Follow the [Phase 4 checklist](docs/ROADMAP.md#phase-4--加固) under A-007. Keep v0.2 candidates in the backlog until v0.1.0 ships.

1. Run the [Phase 3D smoke test](docs/PHASE-3D-SMOKE.md) on 24H2. Include [remaining Phase 2 checks](docs/PHASE-2-SMOKE.md) and [Phase 3C visuals](docs/PHASE-3C-SMOKE.md). Measure focus return separately from 100 consecutive hotkey acquisitions.
2. Record performance, accessibility, recovery and installation results against the same candidate. Keep [probe evidence](docs/PHASE-1-CLOSEOUT.md) separate from product results.
3. Check Windows CI artifacts and the [release checklist](docs/RELEASE.md#6-发布前检查) before marking v0.1.0 ready.

Prioritize hook and window behavior before visual polish. Shared observations can support several criteria. Keep separate decisions and daily logs with recordings for each spike. Retain the 3/3/2-day timeboxes, the Q-009 P0/P1 gate and the full release candidate matrix. Mark unverified native behavior pending until tested on real hardware.

---

## 12. Ambiguity and decision changes

- If a requirement is missing, add an **Open question** to `docs/DEVELOPMENT.md` or ask the maintainer; do not guess silently.
- For an approved decision change, update the current rule and append a dated entry with the reason, impact and migration. Keep prior wording in Git history. Update affected docs and diagrams in the same change.
- `pending-spike` entries must state the observable pass criterion and the product shape on failure; record the spike result in the same change.
- Generated diagrams: edit `docs/diagrams/*.json`, then regenerate the HTML in `docs/diagrams/` with Archify. Do not hand-edit the HTML.
- Never change the license or PR policy without an explicit maintainer decision.
