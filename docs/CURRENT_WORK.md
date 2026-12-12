## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **PR:** https://github.com/st0rax/webagent-rs/pull/231 — Messenger+Relay (`gates.feature_sha`);
  Branch-Tip: `gates.head` in JSON (nicht fest in dieser Zeile)
- **Messenger:** `POST /api/agents/message` → Relay; Chat-UI wartet auf Antwort;
  HTTP-Tests für Message/Transcript auf Loopback
- **Beleg:** `docs/proofs/T-1059/messenger-relay-pr231.md`
- **Live-Smoke:** erst nach Merge/Release > 0.12.25 (aktuelle Spielewiese-EXE =
  `637d881`, ohne Message-API)
- **Naechste Aktion:** Merge #231 (Manifest bereits `0.12.26`) → Tag `v0.12.26` →
  dann Launcher-[Update] / Release-EXE

## 2026-12-12 - Grok-Bot Messenger Relay — PR READY

Steward-Hinweis: `CURRENT_WORK.md` war kurz auf `c1e6bd8` haengen geblieben, waehrend
Feature-Commits (HTTP-Tests `bd08584`) schon auf origin lagen — behoben; keine weiteren
reinen HEAD-Nachzieh-Commits ohne Code.