# spikes/ — Phase 1a prep workspace

Throwaway / prep code for the Orbit Hub Phase 1 spikes. **This is not the Tauri
app scaffold.** The scaffold (`src/` + `src-tauri/`) is gated on the Phase 1b
Windows spikes closing (DECISIONS Q-009).

## Layout

- `core/` — platform-independent pure logic, unit-tested hermetically on Linux:
  - `platform-logic` — hook key classifier, session-lock/clean-exit/safe-mode,
    `CommandLineBuilder`. Lifts into `src-tauri/src/{platform,state,launch}/`.
  - `data-logic` — config schema/validation/migration/round-trip, search
    ranking/matchTier/dedup/pinyin-initials. Lifts into `src-tauri/src/{config,search}/`.
  - `provider-logic` — Everything IPC framing, Listary types/URL, Explorer
    `search-ms:` URL, probe cache/backoff. Lifts into `src-tauri/src/search/providers/`.
- `harness/` — Windows experiments, each with a README and a daily log template:
  - [`gpui-window`](harness/gpui-window/README.md#windows-11-24h2-smoke-test-2026-12-16) — Phase 1b-0 stack evaluation (A-007). The [24H2 hotkey run](harness/gpui-window/README.md#windows-11-24h2-hotkey-run-2026-12-16) reached 105/124. Retest focus with Start open.
  - `win-hook`, `tauri-window`, `provider-icon` — Phase 1b.
- `logs/` — one log page per spike day (Q-009). See `logs/README.md`.

## Run on Linux (now)

```bash
cd spikes
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
```

Core crates must not depend on Windows APIs; all OS/file/network IO is behind
traits with mocks so tests are hermetic (no network, no real system side
effects). Harness binaries print a notice on non-Windows platforms.

## Run on Windows 11 24H2 (Phase 1b)

Follow the [two-round checklist](../docs/DEVELOPMENT.md#15-phase-1-检查清单).
First, test GPUI and the Win hook together using the existing launcher.
After the maintainer decides A-007, test the selected window stack, provider
states and icons together. Use the [build instructions](../docs/DEVELOPMENT.md#8-验证命令)
to prepare the current probes on Linux. The [provider console](harness/provider-icon/README.md) can test local services independently. The standalone `win-hook` and
`tauri-window` binaries are stubs.

Keep the 3/3/2-day timeboxes and separate decisions. Reference shared
measurements in the [daily logs](logs/README.md).

## Rules

- v0.1 scope only; no v0.2 features, no telemetry, no Tauri scaffold here.
- `thiserror` typed errors; no `unwrap`/`expect` on user/OS input.
- New dependencies need a concrete reason (AGENTS.md §6).
- Everything is IPC-only; never HTTP, never auto-start third-party apps.
