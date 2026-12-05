# T-1032 proof: CLI shared Args flatten (Ask/Run/Relay)

> **Referenz.** Task proof for T-1032. Behavior-preserving CLI structure:
> shared clap `Args` with `#[command(flatten)]` for Ask/Run/Relay; `src/cli/`
> module split.

**Claim.** Branch `refactor/T-1032-cli-shared-args`, owner `grok-agent`,
2026-12-06. Depends on T-1031; board also marks T-1036 done (PR #134).

## Delivered

- `src/cli.rs` → `src/cli/mod.rs` + `src/cli/ask_run_relay.rs`
- Shared bags: `BrainHeadlessArgs`, `ChatTurnArgs`, `AutoRunCoreArgs`,
  `RunClaimArgs`, plus typed `AskArgs` / `RunArgs` / `RelayArgs`
- `Commands::{Ask,Run,Relay}` take Args structs; `main.rs` match arms shortened
- Root aliases (`run`, `relay`, `ask`) remain parseable; claim flags stay on `run`

## Line counts

| Path | Lines |
|---|---|
| before `src/cli.rs` | 1510 (wc) |
| after `src/cli/mod.rs` | 1405 (wc) |
| after `src/cli/ask_run_relay.rs` | 128 |

## Non-goals

- No `run` command group
- No alias renames / removals
- No api-serve default changes

## Checks

- Local Windows-gnu cannot link `webagent` bin here (dlltool/winres); CI is gate
- `cargo test -p webagent-core --locked taskboard_invarianten_halten`
- Expected CI: `cargo test --bin webagent --locked cli::`; fmt/clippy
