> **Referenz** — Beleg/Design für T-1061 (Grok-Bot Orchestrator-Mesh + Tools).

# T-1061 — Launcher Agent Mesh (Orchestrator + Direktchat + Tools)

## Produkt

Grok-Bot Instant Messenger:

- Beliebig viele Bots in der Sidebar (kein Limit; CRUD schon da).
- User kann **jeden** Bot direkt anschreiben.
- Primär: **Teamleiter** (`role=orchestrator`) delegiert an Worker (`message_agent` / `@Name`).
- Jeder Turn: Managed Tools `read` / `bash` / `edit` / `write`.

## DoD

- Agent-JSON: `role` (`orchestrator`|`worker`), optional `primary`
- `webagent-api`: managed tool loop (kein `webagent-tui`-Dep)
- Launcher: Orchestrator-Dispatch + Direktchat unverändert nutzbar
- UI: Role/Primary, Orchestrator markiert, Peer/Tool-Zeilen
- Tests grün; CURRENT_WORK in derselben Welle; PR; nach Merge Tag/Release

## Parallelisierung (Worktrees / disjunkte Dateien)

| Scheibe | Pfade | Hinweis |
|---------|-------|---------|
| A Tool-Loop | `crates/webagent-api/src/agent_tools.rs` (+ lib.rs export) | Kein launcher.html |
| B Schema/Dispatch | `crates/webagent-webui/src/launcher.rs` | Wartet auf A-API |
| C UI | `crates/webagent-webui/web/launcher.html` | Role-Form, Hints |
| D Docs/Tests-Glue | `docs/*`, Embed-Tests | Nach A–C |

Basis: `origin/master` @ v0.12.26-Welle. Branch-Vorschlag: `feat/launcher-agent-mesh-tools`.

## Plan

Cursor-Plan: `agent_mesh_tools` (Orchestrator + Direktchat + Tools).

## Implementation status (2026-12-12)

- [x] Slice A: `crates/webagent-api/src/agent_tools.rs` (+ tests)
- [x] Slice B: launcher role/primary + `message_agent` / `@` dispatch
- [x] Slice C: launcher.html role UI + peer lines
- [x] PR #232 + CI + tag **v0.12.27**
- [x] Live smoke: `docs/proofs/T-1061/live-smoke-v0.12.27.md`
