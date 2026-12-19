> **Referenz** — Beleg für T-1058 / GitHub #225 (cmd.exe Shell-Fallback).

# T-1058 — cmd.exe Shell-Fallback (GitHub #225)

## DoD

- Windows-Kaskade: `pwsh` → `powershell.exe` → `cmd.exe` (`/Q /K`)
- `shell_available("cmd.exe")` via `cmd /c ver`
- `wrap_cmd_command`: Temp-`.cmd` mit `chcp 65001` + Marker `__W2T_DONE_{nonce}__%ERRORLEVEL%__`
- Unit-Tests: `cmd_wrapper_writes_temp_script_with_utf8_and_marker`, `cmd_shell_available_probe_works`

## Verifikation

```
cargo test -p webagent-core --lib executor::
```

Merged via PR #226; follow-up: Banner für `betriebs_markdown_hat_eine_wahrheit`.
