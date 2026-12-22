# spikes/ — Phase 1 experiments

Phase 1b closed on 2026-12-18. See the [handoff](../docs/PHASE-1-CLOSEOUT.md) for the remaining regression checks.

## Layout

- [`../src/backend/`](../src/backend/) holds the shared pure logic crates for platform, data and providers.
- `harness/` — Windows experiments, each with a README and a daily log template:
  - [`gpui-window`](harness/gpui-window/README.md#handoff-retest-2026-12-17) — 1.1 hook and 1.2 window checks. Latest ordinary focus run 100/100. Use the [joint checklist](harness/gpui-window/WINDOW-PROVIDER.md) for game transitions, settings and provider checks.
  - `provider-icon` — 1.3 Everything IPC, provider diagnostics and icons.
- `logs/` — one log page per spike day (Q-009). See `logs/README.md`.

## Run on Linux (now)

```bash
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

Core crates must not depend on Windows APIs; all OS/file/network IO is behind
traits with mocks so tests are hermetic (no network, no real system side
effects). Harness binaries print a notice on non-Windows platforms.

## Run on Windows 11 24H2 (Phase 1b)

Follow the [two-round checklist](../docs/DEVELOPMENT.md#15-phase-1-检查清单).
First, test GPUI and the Win hook together using the existing launcher.
Then test GPUI windows, provider
states and icons together. Use the [build instructions](../docs/DEVELOPMENT.md#8-验证命令)
to prepare the current probes on Linux. The [provider console](harness/provider-icon/README.md) can test local services independently. The GPUI harness covers both hooks and windows. Keep separate hook records using the [hook log template](harness/gpui-window/HOOK-LOG-TEMPLATE.md).

Keep the 3/3/2-day timeboxes and separate decisions. Reference shared
measurements in the [daily logs](logs/README.md).

## Rules

- v0.1 scope only; no v0.2 features, no telemetry, no app scaffold here.
- `thiserror` typed errors; no `unwrap`/`expect` on user/OS input.
- New dependencies need a concrete reason (AGENTS.md §6).
- Everything is IPC-only; never HTTP, never auto-start third-party apps.
