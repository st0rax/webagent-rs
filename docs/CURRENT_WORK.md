## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `feat/launcher-agent-session-context` (T-1062)
- **Inhalt:** Provider-Session-URL pro Launcher-Agent (echter Chat-Kontext,
  kein Transcript-Paste). Relay restore + Capture; Tool-Runden teilen URL;
  `data/agents/<name>.session.json`
- **Tests:** `agent_resume_url_skips_new_chat_and_captures_url`,
  `agent_session_url_roundtrip_and_brain_gate` gruen
- **PR:** https://github.com/st0rax/webagent-rs/pull/233
- **Naechste Aktion:** CI gruen → Merge → Tag v0.12.28 → Live-Smoke
  (Folgefrage erinnert sich an „Montag“)

## 2026-12-12 - T-1062 in Arbeit (Session-Kontext)

Grok-Bot-Nachbau: Mesh (T-1061 / v0.12.27) konnte kommunizieren und Tools
nutzen, behielt aber keinen Provider-Thread. Fix: durable Conversation-URL
pro Agent speichern und vor dem Turn wiederherstellen.

## 2026-12-12 - T-1061 SHIPPED (v0.12.27)

Grok-Bot Mesh: beliebig viele Bots, Direktchat, Teamleiter-Delegation,
Managed Tools. Belege: Unit-Tests, CI, Live-Smoke auf Release-EXE.
