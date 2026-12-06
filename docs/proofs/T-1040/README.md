# T-1040 proof: split brain_probe.rs

> **Referenz.** Task proof for T-1040. Behavior-preserving structure change:
> monolith `brain_probe.rs` → `brain_probe/{mod,types,rules,scripts,text,classify,collect,verdict,tests}.rs`.

**Claim.** Branch `refactor/T-1040-brain-probe-modules`, owner `grok-agent`,
2026-12-06. Depends on T-1038.

## Delivered

- Removed `crates/webagent-transport/src/brain_probe.rs`.
- New module tree under `brain_probe/`:
  - `mod.rs` — public re-exports (`Candidate`, `Proposal`, `Verdict`, `classify`, …)
  - `types.rs` — `Candidate` / `Proposal`
  - `rules.rs` — matching `Rule` / `RULES`
  - `scripts.rs` — `PROBE_SCRIPT` / `TEXT_PROBE_SCRIPT`
  - `text.rs` — text-container collect + selectors
  - `classify.rs` — pure classification
  - `collect.rs` — browser collect / probe / stop_diff / login heuristic
  - `verdict.rs` — live verify + proof outcome helpers
  - `tests.rs` — former inline unit tests
- Public API paths (`crate::brain_probe::*`) unchanged.

## Line counts

| Path | Lines |
|---|---|
| before `brain_probe.rs` | 2187 |
| after `mod.rs` | 44 |
| after `types.rs` | 102 |
| after `rules.rs` | 327 |
| after `scripts.rs` | 120 |
| after `text.rs` | 66 |
| after `classify.rs` | 165 |
| after `collect.rs` | 114 |
| after `verdict.rs` | 223 |
| after `tests.rs` | 1057 |

All production modules under the DoD ideal of <1000 lines.

## Non-goals

- No new probe semantics or capability-level changes.
- No second proof store.
- No `webview_runtime` work (T-1039).

## Checks

- `cargo test -p webagent-transport --locked --no-default-features brain_probe::`
  → 45 passed
- `cargo clippy -p webagent-transport --locked --no-default-features -- -D warnings`
  → clean
- `cargo fmt -p webagent-transport`

## Merge

- PR **#143** merged as `a4f607d` on 2026-12-06; CI green.
- Arch ratchet: skip module-local `tests.rs`; shrink benchmark cycle exception.
  Board status `done`.
