> **Referenz** — Live-Smoke T-1061 auf GitHub-Release v0.12.27.

# Live smoke — v0.12.27 orchestrator mesh + tools

**Date:** 2026-12-12  
**Binary:** `webagent 0.12.27 (f25eb5779)` from GitHub Release  
**Launcher:** `webagent launcher --no-open` → `http://127.0.0.1:54339/`

## Agents

- `teamlead` — `role=orchestrator`, `primary=true`
- `coder` — `role=worker`

## 1) Tool execution (worker)

`POST /api/agents/message` → coder: read `Cargo.toml` version  

- HTTP **200**
- `tools_used`: `["read"]`
- `reply`: `0.12.27`

## 2) Inter-agent (orchestrator → worker)

`POST /api/agents/message` → teamlead: ask coder via `message_agent` what 2+2 is  

- HTTP **200**
- `tools_used`: `["message_agent"]`
- `delegations`: `[{ "agent": "coder", "reply": "2 + 2 = 4." }]`
- Transcript coder: `peer` from teamlead + agent reply
- Transcript teamlead: `peer` Antwort von coder + agent summary
