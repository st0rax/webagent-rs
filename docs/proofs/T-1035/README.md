# T-1035 proof: split send.rs into attach / submit / diagnostics

> **Referenz.** Task proof for T-1035. Behavior-preserving structure change:
> monolith `browser/send.rs` → `browser/send/{mod,attach,submit,diagnostics,tests}.rs`.

**Claim.** Branch `refactor/T-1035-send-modules`, owner `grok-agent`,
2026-12-06. Depends on T-1034 (PR #130 merged).

## Delivered

- `crates/webagent-transport/src/browser/send.rs` removed.
- New module tree:
  - `send/mod.rs` — free helpers, strat_*, `send_with_attachments`
  - `send/attach.rs` — image-gen / upload / paste / CDP attach
  - `send/submit.rs` — `send_generic`, fill/verify/proof helpers
  - `send/diagnostics.rs` — submit failure text + attach/submit traces
  - `send/tests.rs` — former inline unit tests
- `browser/mod.rs` still `mod send;` (directory module).
- No selector / submit-strategy behavior change.

## Line counts (production + tests)

| Path | Lines |
|---|---|
| before `send.rs` | 2089 |
| after `send/mod.rs` | 131 |
| after `send/attach.rs` | 991 |
| after `send/submit.rs` | 481 |
| after `send/diagnostics.rs` | 201 |
| after `send/tests.rs` | 325 |

All production files under the DoD ideal of <1000 lines (`attach.rs` 991).

## Non-goals

- No new submit strategies.
- No `verify.rs` split (T-1036).
- No live provider re-cert in this slice.

## Checks

- `cargo test -p webagent-transport --locked --no-default-features browser::send::`
  → 12 passed
- `cargo clippy -p webagent-transport --locked --no-default-features -- -D warnings`
  → clean
- `cargo fmt -p webagent-transport`
- `cargo test -p webagent-core --locked taskboard_invarianten_halten` → ok after mirror sync
- Board/CURRENT_WORK updated; CI on PR **#132** green; merged as `913e237`
