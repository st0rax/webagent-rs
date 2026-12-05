# T-1033 proof: Diagnose-JSON unify

> **Referenz.** Task proof for T-1033. Hardens check/diagnose JSON to a shared
> envelope (`schema_version` + `command` + `ok`) without changing api-serve defaults.

**Claim.** Branch `feature/T-1033-diagnose-json-unify`, owner `grok-agent`,
2026-12-06.

## Delivered

- `DiagnoseArgs --json` + structured live-diagnose payload via
  `diagnose_json_value` (testable without browser).
- Doctor JSON gains the same envelope fields (`schema_version`, `command`).
- `check --help` documents diagnose/doctor/selftest JSON contract.
- Unit: `t1033_diagnose_json_envelope`; CLI parse: `diagnose --json`.

## Schema (diagnose)

```json
{
  "schema_version": 1,
  "command": "diagnose",
  "ok": true,
  "brain": "claude",
  "healthy": true,
  "session_state": "Ready",
  "logged_in": true,
  "login_button_visible": false,
  "composer_found": true,
  "assistant_count": 0,
  "cloudflare": false,
  "url": "…",
  "send_probe": "skipped|ok|failed"
}
```

## Non-goals

- No `run` group
- No api-serve default-brain change
- No Send/Verify refactor

## Checks

- CI: `cargo test --bin webagent --locked cli::` + ops unit test
- Board: T-1037 marked done (PR #136); T-1033 claimed here
