# T-1034 proof: unify send pipeline

> **Referenz.** Task proof for T-1034. Behavior-preserving structure change:
> one send pipeline driven by selector data; no `send_gemini` / `send_qwen`.

**Claim.** Branch `refactor/T-1034-send-pipeline-unify`, owner `grok-agent`,
2026-12-05. Depends on T-1031 (PR #129 merged).

## Delivered

- `BrainBackend::send` always calls `send_generic`.
- Removed `send_gemini` / `send_qwen` implementations.
- Selector keys (semantic, not function names):
  - gemini: `send_handle_interruptions`, `submit_mode=alternate_click_enter`,
    `submit_max_attempts=3`, `submit_settle_ms=200`,
    `submit_click_settle_ms=400`, `submit_retry_when_disabled`
  - qwen: `submit_mode=alternate_click_enter`, `submit_max_attempts=4`,
    `submit_settle_ms=300`
- Drift closed vs old forks: preflight / `wake_renderer` / `user_baseline` apply
  on the shared path for all brains (including former gemini/qwen).
- Regression test `t1034_gemini_qwen_nutzen_submit_mode_statt_send_strategy`.

## Non-goals

- No split of `send.rs` into modules (T-1035).
- No `verify.rs` decomposition (T-1036).
- No live provider re-cert in this slice (unit/selector tests).

## Checks

- `cargo test -p webagent-transport --locked --no-default-features browser::send::`
  → 12 passed (inkl. `t1034_gemini_qwen_nutzen_submit_mode_statt_send_strategy`)
- `cargo test -p webagent-core --locked taskboard_invarianten_halten` → ok
- Board/mirror/CURRENT_WORK updated; CI on PR is the full gate
