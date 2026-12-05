# T-1037 proof: nest tui/benchmark under `dev`

> **Referenz.** Task proof for T-1037. Behavior-preserving CLI nest:
> canonical `webagent dev tui|benchmark`; root aliases stay parseable but hidden.

**Claim.** Branch `feature/T-1037-dev-tui-benchmark-nest`, owner `grok-agent`,
2026-12-06.

## Delivered

- `TuiArgs` / `BenchmarkArgs` extracted; root `Commands::{Tui,Benchmark}` are
  `hide = true` aliases.
- `DevCommands::{Tui,Benchmark}` added; `dispatch_dev` routes both.
- Regression test `t1037_tui_benchmark_unter_dev_mit_root_alias`.

## Non-goals

- No `run` group
- No TUI feature expansion
- No Send/Verify changes

## Checks

- CI gate: `cargo test --bin webagent --locked cli::` (local Windows-gnu cannot
  link the bin without dlltool)
- Board/CURRENT_WORK/CLI_GROUPS updated
