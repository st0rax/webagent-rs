> **Referenz** — Beleg/Design für T-1062 (Launcher-Agent Provider-Session-Kontext).

# T-1062 — Agent Provider-Session-URL (Grok-Bot Kontext)

## Problem

Mesh (T-1061) kann agentenübergreifend kommunizieren und Tools nutzen, behält
aber **keinen** Provider-Chat-Kontext: jeder Turn startete `new_chat`. Transcript-
Paste reicht nicht (falsche Erinnerung, Token-Burn).

## Lösung

Pro Agent die **durable Provider-Thread-URL** speichern und vor dem nächsten Turn
wiederherstellen (`restore_conversation`), analog zum Chat-Pool.

| Schicht | Verhalten |
|---------|-----------|
| Relay | `relay_agent_turn(resume_url)` → Restore vor Send; Captured URL zurück |
| agent_tools | Tool-Runden teilen dieselbe Session-URL |
| Launcher | `data/agents/<name>.session.json` `{brain,url}`; Brain-Mismatch → verwerfen |

## DoD

- [x] `RelayBackend::relay_restore_conversation` verdrahtet
- [x] `relay_agent_turn` + Capture in Turn-Loop
- [x] Managed-Tool-Loop setzt Resume über Runden fort
- [x] Launcher persistiert/lädt Session; Delete/Brain-Wechsel räumt auf
- [x] Unit: `agent_resume_url_skips_new_chat_and_captures_url`, `agent_session_url_roundtrip_and_brain_gate`
- [x] Orchestrator-Prompt: Team-Pipeline Coder→Reviewer→(REVIEW_OK)→GitHub+Dokumentator
- [x] PR #233 + CI (merged `72a88c7`)
- [x] Tag/Release `v0.12.28` + GitHub-Asset (`webagent-windows-x86_64.exe`, 2026-12-12)
- [x] Live-Smoke Session-Kontext (`session-context-smoke.md`, v0.12.28)
- [x] Merge-Welle 2026-12-21: Upstream d719b36 + T-1062 integriert, lokale Gates grün (`merge-wave-20261221.md`); Master-Merge/Tag/Release/Deploy folgen
- [ ] Live-Smoke volle Team-Pipeline (`live-smoke-autoresearch-ship.md`, v0.12.29)

## Team-Pipeline (Abnahme)

Messenger-Szenario: Teamleiter startet **autoresearch-self** (Ideen-Konsens), prüft jeden
Schritt (**Freigabe-Gate** oder Nachbesserung), dann seriell Coder → Reviewer →
GitHub-Pfleger (Ship/Release-EXE) → Dokumentator (CURRENT_WORK). Siehe
[`live-smoke-autoresearch-ship.md`](live-smoke-autoresearch-ship.md).

## Non-Goals

- Transcript in den Prompt stopfen
- Parallele Turns auf demselben Shared-Tab gleichzeitig
- Forced Re-Login bei False-Negative Login-Probe
- Cloud-VM / Vault / Always-on wie Original-Grok-Bot
