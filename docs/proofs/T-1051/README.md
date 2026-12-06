# T-1051 proof: webagent-webui workspace member

> **Referenz.** Behavior-preserving crate extraction after T-1050 board open.

**Claim.** Branch `refactor/T-1051-webagent-webui-crate`, owner
`grok-agent`, 2026-12-06. Depends on T-1050.

## Delivered

- Workspace member `crates/webagent-webui` (depends on `webagent-core`,
  `webagent-api`, `webagent-transport`, `webagent-benchmark`; optional
  `webview` feature forwards to transport/core).
- Moved modules: `web_ui`, `web_ui_api`, plus tightly coupled `group_run` and
  `fakebrain` (UI routes/tests; avoids library → root cycle).
- Embedded asset `web/index.html` moved to `crates/webagent-webui/web/` so
  `include_str!("../web/index.html")` keeps resolving inside the crate.
- Root re-exports via `pub use webagent_webui::*`.
- `tests/arch_layers.rs`: crate label `webui`, allowed pairs
  root/webui → core|api|transport|benchmark; scan prefix `webagent_webui::`.
- `docs/arch/CRATE_SPLIT.md` §10.3 dependency line updated for webui edges.

## Non-goals

- No `webagent-tui` move (T-1052).
- No CLI jobs-Nest (F-jobs).
- No Semver/Tag/Release.

## Checks

- Local Windows-gnu cannot link full root tests (ring/gcc); rely on CI
  (`arch_layers`, clippy, cargo test).
- `ensure-bridge` / `api serve` untouched.
- Board invariants: `cargo test -p webagent-core --locked taskboard_invarianten_halten`.

## Merge

- PR **#165** merged as 6cf42d6 on 2026-12-06; CI green. Board status done.
