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
- [x] Merge-Welle 2026-12-21: Upstream d719b36 + T-1062 integriert, lokale Gates grün (`merge-wave-20261221.md`); Master-Merge `d2b9749`, Release `v0.12.35` (`aae4434`, Run 50805765681 success), Deploy `DEPLOY_OK C9F1863F9143…` mit Doctor 23/23 und test-bridge 9/9. Details: `deploy-v0.12.35-20261221.md`.
- [~] Live-Smoke volle Team-Pipeline (`live-smoke-autoresearch-ship.md`) — teilweise ausgeführt 2026-12-21: Autoresearch ✅ (Top-1: kill-tree Fix), Coder ✅ (rust_coder/gemini, `src/commands/ops.rs`, Tests grün), Reviewer ⚠️ (`REVIEW_FINDINGS`, 4 nicht-blockierende Findings, kein `REVIEW_OK`), Orchestrator ❌ (claude kein Kontingent bis 23:20 Uhr, `ABSENDEKNOPF_DEAKTIVIERT`), github_pfleger/dokumentator nicht über Launcher. Commit `84d1521` auf `feat/smoke-killtree-run-command` als OpenCode-Agent gepusht (kein Force-Push, kein Master-Merge, kein Tag, kein Release, kein Deploy). Kein `live_review_ok`, kein Release-Asset bestätigt. Details: `live-smoke-autoresearch-ship-20261221.md`.

## Ship/Deploy v0.12.35 (2026-12-21)

- **0.12.34 nicht deployed:** Der volle Deploy lief bis `test-bridge`; `opencode tool-loop` war nach 198,1 s abgebrochen (Bridge-Timeout 180 s), Rollback auf `0.12.33`. Ein manueller Deploy mit `-SkipVerify` zeigte den echten Code-Defekt: direkte API-Prompts wurden mit dem Management-Cap von 8.000 Zeichen abgelehnt (Opencode-Prompt 25.939 Zeichen, `prompt_zu_lang`).
- **0.12.35-Fix:** Commit `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1` (`fix(api): keep direct API prompts out of managed prompt budget`): neue `max_direct_prompt_chars_for` (nicht-Gemini 300.000, Gemini behält den Composer-Cap) im `relay_single_turn_checked`; der Managed-Loop kuerzt weiter über `max_prompt_chars_for`. Version `0.12.35`, Tag `v0.12.35`, Release-Run `50805765681` success; Assets `webagent-windows-x86_64.exe` SHA-256 `C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`, `WebView2Loader.dll` SHA-256 `465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`.
- **Deploy:** `deploy-release.ps1` aus dem Release-Asset, Backup `backups\deploy-20261221-165102`, Exchange 16:51:04, Verifikation bis 16:55:27. Doctor 23/23 OK (`PASS: Setup konsistent`), test-bridge 9/9 OK (`opencode tool-loop` 88,2 s; `PASS: Bridge vollstaendig gruen`), `DEPLOY_OK C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`. State: `binary_sha256` = C9F1863F9143..., `binary_version` = `webagent 0.12.35 (aae4434ef)`, Bridge health ok, PID unveraendert 35904.
- **Erster 0.12.35-Attempt fehlte im Doctor:** Der lokale Doctor kannte die Modellmenge nur bis `0.12.34`; bei `0.12.35` blieb `expectedModelIds` null und der Auth-/Modellcheck schlug fail-closed fehl. Automatischer Rollback auf `0.12.33`. Korrektur: `doctor.ps1` ergaenzt `0.12.35` mit demselben 10-Modell-Satz; erneuter vollstaendiger Deploy grün.
- **Regressionsprobe:** Der vorher abgelehnte 25.939-Zeichen-Prompt lief mit `0.12.35` durch (`opencode run --auto --model webagent/chatgpt`, EXIT=0, `probe.txt` mit Marker `PROBE-798c929d` erstellt, Bridge-PID 35904 unveraendert).
- **Grenzen:** Der volle Live-Autoresearch→Ship-Pipeline-Lauf wurde nicht ausgeführt; vorliegen sind nur `live-hub-review-ok.md` (Teilstrecke, 2026-12-12) und `session-context-smoke.md` (v0.12.28). Kein `live_review_ok` für die Pipeline. `0.12.34` existiert als Release, ist aber nicht deployed und durch `0.12.35` ersetzt.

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
