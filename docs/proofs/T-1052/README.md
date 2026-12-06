# T-1052 proof: webagent-tui workspace member

> **Referenz.** Behavior-preserving crate extraction after T-1051.

**Claim.** Branch `refactor/T-1052-webagent-tui-crate`, owner
`grok-agent`, 2026-12-06. Depends on T-1050.

## Delivered

- Workspace member `crates/webagent-tui` (depends on core/api/transport/
  benchmark/controller; optional `tui` + `webview` features).
- Moved modules: `tui*`, `bin_hooks`, `chat_tui`, `brain_grid`, `brain_wall`,
  `repl/`, plus tightly coupled `welcome`, `canary`, `autoresearch` (avoids
  library → root cycle).
- Phase-B Controller-Adapter stays on root (`bench_phase_b`); TUI `/evolve`
  calls it via `bin_hooks::set_phase_b_runner` installed from `main`.
- `panel_sink` remains in `webagent-transport` (CRATE_SPLIT §10.3).
- Root re-exports via `pub use webagent_tui::*`.
- `tests/arch_layers.rs`: crate label `tui` + allowed pairs.

## Non-goals

- No Semver/Tag/Release.
- No F-jobs CLI nest.

## Checks

- Local Windows-gnu cannot link full root tests; rely on CI.
- `ensure-bridge` / `api serve` untouched.
- Board invariants: `taskboard_invarianten_halten`.

## Merge

- PR **#167** merged as 948fa7e on 2026-12-06; CI green (incl. Windows volle
  Features). Board status done.
