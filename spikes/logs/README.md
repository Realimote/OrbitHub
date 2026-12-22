# Spike logs (Q-009)

One log page per spike day. Copy the relevant harness `LOG-TEMPLATE.md` here as
`<harness>-YYYY-MM-DD.md`. For separate hook results use the [hook template](../harness/gpui-window/HOOK-LOG-TEMPLATE.md) and keep the `win-hook-YYYY-MM-DD.md` naming convention.

For joint runs, record the build ID, environment, measurements and recording
once. In each other spike's daily page, cite that page and the relevant rows or
timestamps, then add only its own observations, missing cases and decision.
Reuse evidence only as described in [TESTING §5](../../docs/TESTING.md#5-windows-手测矩阵).

Each page records or references the machine/OS, goal, observations, metrics and
per-criterion results. Explain the decision to continue, degrade or fail.
A spike is declared passed by the maintainer against the observable criteria in
`DECISIONS.md` A-007 and `docs/ROADMAP.md` §1.1–1.3. Daily log pages are local working records (gitignored);
record the explicit pass/fail decision in `DECISIONS.md` per Q-009. Do not commit
secrets or full command lines containing secrets.
