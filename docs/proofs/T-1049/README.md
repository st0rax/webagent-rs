# T-1049 proof: webagent-controller workspace member

> **Referenz.** Behavior-preserving crate extraction after T-1048.

**Claim.** Branch `refactor/T-1049-webagent-controller-crate`, owner
`grok-agent`, 2026-12-06. Depends on T-1046 + T-1047 + T-1048.

## Delivered

- Workspace member `crates/webagent-controller` (depends on `webagent-core` +
  `webagent-api` for `CommsStore`).
- Moved modules: `controller/` (Plan/Act/Observe) and `memory` (JSONL store;
  only non-core dependency of the controller).
- Root re-exports via `pub use webagent_controller::*`. Factory/`counting`
  stay on root.
- `tests/arch_layers.rs`: crate label `controller`, allowed pairs
  root/controller → core|api; scan prefix `webagent_controller::`.
- Controller tests no longer import `benchmark::is_external_block` (local
  helper; avoids controller → benchmark crate edge).

## Non-goals

- No TUI/WebUI crates (F4).
- No Semver/Tag/Release.
- Factory/Binary installation stays on root.

## Checks

- Local Windows-gnu cannot link full root tests; rely on CI
  (`arch_layers`, clippy, cargo test).
- `ensure-bridge` / `api serve` untouched.

## Merge

- PR **#161** merged as cd128c7 on 2026-12-06; CI green. Board status done.
