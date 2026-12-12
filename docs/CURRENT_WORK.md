## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Basis:** **v0.12.26** gemergt/released (Messenger-Relay T-1060 done)
- **Naechstes Feature:** **T-1061** Grok-Bot Mesh — Orchestrator + Direktchat + Tools
  (`free`; Branch `feat/launcher-agent-mesh-tools`)
- **Design:** `docs/proofs/T-1061/README.md` — Parallel-Scheiben A–D
- **Spielewiese:** Desktop war 0.12.18 → auf GitHub-Asset **v0.12.26** heben
- **Naechste Aktion:** T-1061 claimen (eine Scheibe / Worktree) und implementieren

## 2026-12-12 - T-1061 Agent Mesh freigegeben (Handoff)

Nach v0.12.26 Live-Smoke: naechstes Ziel ist Grok-Bot-Teammodus.

- Beliebig viele Bots (Sidebar CRUD bleibt).
- Primär User↔Teamleiter; Teamleiter↔Worker via `message_agent` / `@`.
- Jederzeit Direktchat mit jedem Worker.
- Managed Tools im Agent-Turn (`webagent-api`, nicht tui-Dep).

Parallele Agenten: getrennte Worktrees oder disjunkte Scheiben laut T-1061-Proof.
Kein Venice/autorotate-Stash in diesem Ticket.

## 2026-12-12 - Grok-Bot Messenger Relay — SHIPPED (v0.12.26)

PR #231 @ `0973f79`; Tag v0.12.26; Live-Smoke
`docs/proofs/T-1059/live-smoke-v0.12.26.md`.
