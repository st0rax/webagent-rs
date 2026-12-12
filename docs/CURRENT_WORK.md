## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `feat/launcher-agent-chat-layout` (PR #231)
- **Goal:** Grok-Bot-Messenger funktional — viele Agenten, je Chat → WebAgent-Relay.
- **API:** `POST /api/agents/message` (brain=auto → erster eingeloggter Pool-Brain).
- **Layout:** Chat oben, Form unten; Transcript pro Agent.
- **Naechste Aktion:** Push #231; Venice-Stash separat; Tag `v0.12.26` nach Merge.

## 2026-12-12 - Grok-Bot Messenger Relay — IN PROGRESS

Mehrere Agenten = mehrere parallele Relay-Turns (Launcher-Thread pro Request).
Aufgabe steckt im Prompt; Auge steuert sichtbares WebView.
