## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Release:** **v0.12.26** — Merge #231 @ `0973f79`, Tag + GitHub-Asset
  `webagent-windows-x86_64.exe` (Launcher **[Update]**)
- **Messenger:** `POST /api/agents/message` → Relay; Chat-UI; HTTP-Tests auf Loopback
- **Beleg:** `docs/proofs/T-1059/messenger-relay-pr231.md`
- **Live-Smoke:** Owner — ein Agent, Nachricht senden, Relay-Antwort im Chat (eingeloggt
  Brain fuer `brain=auto`)
- **Naechste Aktion:** Live-Smoke bestaetigen; T-1060 `done` nach Beleg

## 2026-12-12 - Grok-Bot Messenger Relay — PR READY

Steward-Hinweis: `CURRENT_WORK.md` war kurz auf `c1e6bd8` haengen geblieben, waehrend
Feature-Commits (HTTP-Tests `bd08584`) schon auf origin lagen — behoben; keine weiteren
reinen HEAD-Nachzieh-Commits ohne Code.