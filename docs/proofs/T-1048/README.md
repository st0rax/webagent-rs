# T-1048 proof: webagent-benchmark workspace member

> **Referenz.** Behavior-preserving crate extraction after T-1047 facade.

**Claim.** Branch `refactor/T-1048-webagent-benchmark-crate`, owner
`grok-agent`, 2026-12-06. Depends on T-1046 + T-1047.

## Delivered

- Workspace member `crates/webagent-benchmark` (depends on `webagent-core`).
- Moved modules: `benchmark/` (incl. harvest/scoring), `runs_report`,
  `self_research`, `design_vote`, `knockout`, `round_tally`, `target_check`.
- New `git_ops` in the member for git/eval helpers previously pulled from
  `autoresearch` (controller-backed `autoresearch` stays on root).
- Root re-exports via `pub use webagent_benchmark::*` (+ harvest/scoring
  aliases). `bench_phase_b` stays on root (Controller adapter).
- `tests/arch_layers.rs`: crate label `benchmark`, allowed pairs
  root/benchmark → core; scan prefix `webagent_benchmark::`.
- `docs/arch/layers.toml`: `git_ops` under L7.

## Non-goals

- No `webagent-controller` move (T-1049).
- No TUI/WebUI crates (F4).
- No Semver/Tag/Release.

## Checks

- Local Windows-gnu cannot link full root tests; rely on CI
  (`arch_layers`, clippy, cargo test).
- `ensure-bridge` / `api serve` untouched.

## Merge

- PR **#159** merged as 959d05d on 2026-12-06; CI green. Board status done.
