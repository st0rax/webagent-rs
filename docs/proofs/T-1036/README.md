# T-1036 proof: decompose verify.rs + shared submission_proof

> **Referenz.** Task proof for T-1036. Behavior-preserving structure change:
> monolith `browser/verify.rs` → `browser/verify/{mod,menus,navigation,generation,tests}.rs`
> plus shared `browser/submission_proof.rs`.

**Claim.** Branch `refactor/T-1036-verify-decompose`, owner `grok-agent`,
2026-12-06. Depends on T-1034; follows T-1035 (`send/` split).

## Delivered

- Removed `crates/webagent-transport/src/browser/verify.rs`.
- New module tree:
  - `verify/mod.rs` — public API, Trace/VerifyResult, helpers
  - `verify/menus.rs` — model/effort roundtrips
  - `verify/navigation.rs` — open_section / new_chat_outcome
  - `verify/generation.rs` — chat/stop/new_chat sequence
  - `verify/tests.rs` — former inline unit tests
- `submission_proof.rs` — `submission_is_proven` shared (moved out of `send/`)
- `browser/mod.rs` registers `submission_proof`; `mod verify;` stays a directory.

## Line counts

| Path | Lines |
|---|---|
| before `verify.rs` | ~2488 (incl. tests) |
| after `verify/mod.rs` | 451 |
| after `verify/menus.rs` | 461 |
| after `verify/navigation.rs` | 111 |
| after `verify/generation.rs` | 405 |
| after `verify/tests.rs` | 1111 |
| `submission_proof.rs` | 20 |

Production verify modules all under the DoD ideal of <1000 lines. Tests live
outside the production files (DoD: tests not >40% of a remaining god-file).

## Non-goals

- No new capability kinds.
- No live provider re-cert in this slice.

## Checks

- `cargo test -p webagent-transport --locked --no-default-features browser::verify::`
  → 41 passed
- `cargo test -p webagent-transport --locked --no-default-features browser::send::`
  → 12 passed
- `cargo clippy -p webagent-transport --locked --no-default-features -- -D warnings`
- `cargo fmt -p webagent-transport`
