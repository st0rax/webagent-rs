## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `feat/T-1059-launcher-grok-bot` → **0.12.25**
- **Goal:** Grok-Bot-Messenger als Launcher-Default (Sidebar-Agenten,
  [Neuer Agent] Name/Aufgabe/Brain=auto; alte UI hinter [Settings]).
- **Stand:** API `GET/POST/DELETE /api/agents` + Messenger-Default-UI;
  Persistenz-Test + `docs/proofs/T-1059/`; accidental autorotate-WIP entfernt
  (compile gegen master). Status-Prompt erst in Settings.
- **TASKBOARD:** T-1059 claimed (`grok-agent`).
- **Policy:** kein Spielewiese-Deploy; Ship nur mit GitHub-Asset.
- **PR:** https://github.com/st0rax/webagent-rs/pull/228
- **Naechste Aktion:** CI grün → Merge → Tag `v0.12.25` + Release-Asset.

## 2026-12-12 - T-1059 Launcher Grok-Bot Messenger — IN PROGRESS

### Geändert
- `Cargo.toml` / `Cargo.lock`: Version **0.12.25**
- `crates/webagent-webui/src/launcher.rs`: Agents-CRUD unter `data/agents/*.json`
- `crates/webagent-webui/web/launcher.html`: Default-View = Messenger;
  Settings wrappt Pool/Login/Update/Evolve; Neuer Agent = Name/Aufgabe/Brain=auto
- `docs/TASKBOARD.md` + `.json`: T-1059 claimed

### Nicht in diesem Ship
- Spielewiese-Deploy
- Live-Chat-Dispatch der Agenten
