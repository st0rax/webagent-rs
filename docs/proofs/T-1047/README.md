# T-1047 proof: Benchmark↔Controller facade / cycle shrink

> **Referenz.** Behavior-preserving structure for Phase-20 crate extraction.

**Claim.** Branch `refactor/T-1047-benchmark-controller-facade`, owner
`grok-agent`, 2026-12-06. Depends on T-1046.

## Before (production graph)

- Grandfathered cycle exception:
  `cycle:bench_harvest,bench_scoring,benchmark,runs_report`
- Hard production edge `benchmark → controller` via `bench_run` /
  `ControllerPhaseBRunner` inside `benchmark/pipeline`
- `PhaseBRunner` trait already existed for tests; production still constructed
  `AgentController` inside the benchmark module

## After

1. **Absorb** `bench_harvest` + `bench_scoring` as `benchmark::{bench_harvest,bench_scoring}`
   (root `pub use` aliases for path compatibility).
2. **Break** `runs_report → benchmark`: local `status_looks_external_block`
   (same heuristics as `is_external_block`; no import cycle).
3. **Move** Controller adapter to `src/bench_phase_b.rs`
   (`ControllerPhaseBRunner` + `run_benchmark` + `bench_run`).
   Benchmark keeps `PhaseBRunner` + `run_benchmark_with` only.
4. Call sites: `tui.rs`, `commands/research.rs` → `bench_phase_b::run_benchmark`.
5. Remove the four-module cycle line from `docs/arch/layer_exceptions.txt`.

## Non-goals

- No new workspace member (T-1048/T-1049).
- No Semver / CLI rename beyond entry-path move of `run_benchmark`.

## Checks

- Local Windows-gnu: root `cargo test`/`arch_layers` blocked (no gcc/dlltool);
  rely on CI.
- `git diff --check`
- Expected: `arch_layers` green with one fewer cycle exception.

## Merge

- PR **#157** merged as ed79f6d on 2026-12-06; CI green. Board status done.
