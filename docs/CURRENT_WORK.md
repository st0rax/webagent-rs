## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Release:** **v0.12.26** — Merge #231 @ `0973f79`, Tag + GitHub-Asset
  `webagent-windows-x86_64.exe` (Launcher **[Update]**)
- **Messenger:** `POST /api/agents/message` → Relay; Chat-UI; HTTP-Tests auf Loopback
- **Beleg:** `docs/proofs/T-1059/messenger-relay-pr231.md`
- **Live-Smoke:** OK auf Release-EXE — `docs/proofs/T-1059/live-smoke-v0.12.26.md`
  (relay 200, `brain=chatgpt`, Antwort `ok`)
- **Naechste Aktion:** Spielewiese-EXE von 0.12.18 auf GitHub-Asset **v0.12.26** heben
  (Desktop noch alt; **[Update]** nach Deploy)

## 2026-12-12 - Grok-Bot Messenger Relay — PR READY

Steward-Hinweis: `CURRENT_WORK.md` war kurz auf `c1e6bd8` haengen geblieben, waehrend
Feature-Commits (HTTP-Tests `bd08584`) schon auf origin lagen — behoben; keine weiteren
reinen HEAD-Nachzieh-Commits ohne Code.