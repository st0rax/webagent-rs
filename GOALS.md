# GOALS — Nordstern

## G-001 ✅ ABGESCHLOSSEN (12.09.2026, v0.11.3)
> Fertig: Webagent-Rust zu funktionierendem Bazaar-Projekt. Beleg: `docs/proofs/G-001/g001-abschluss-2026-09-12.json`.

## G-002 ✅ ABGESCHLOSSEN (25.11.2026, eng begrenzt)
> Ziel: T-961 live evidence — chatgpt ruft nach einem erfolgreichen Werkzeugaufruf in derselben Sitzung weiter Werkzeuge auf, belegt durch rohe Pi-Transkripte.
>
> Der Eigentümer hat am 2026-11-25 die autonome Fortführung bis zur Endabnahme freigegeben. Unter `docs/proofs/T-961/semantic-denial-retry/` liegen zwei kausale Live-Läufe: Die semantische Werkzeugverweigerung wurde ausgelöst, der einmalige Frisch-Chat-Retry griff, und beide Läufe endeten mit 5/5 echten Werkzeugturns und strict PASS. 14 strict-clean Läufe insgesamt. T-961 ist `done`. Die ursprünglich ebenfalls geforderte Kontozustands-Notiz wurde **nicht** nachgeliefert und keine Kontoeinstellung geändert; die Ursache des Modellverhaltens bleibt nicht isoliert. Andere Fehlerklassen (vorzeitiger Textabschluss, UI-Sendefehler) sind nicht adressiert. Merge, Tag, Release und Deployment sind **nicht** Teil der Abnahme.

## Offene Gates / Produktbogen (Stand 2026-12-02)

- ~~**T-961 / G-002**~~ erledigt (enge Retry-Abnahme; Kontozustandsprüfung bewusst ausgelassen).
- ~~**Terminal-Chat #116**~~ Slices 1–3 (T-1024..T-1026): Viewport, Continuity, Streaming/Cancel, Tool-Status-Leiste. Deferred optional: AgentController-/Bridge-Tool-Events in `webagent chat`, Token-Metriken nur mit echten Backend-Werten, chat/repl/tui vereinheitlichen.
- ~~**T-1028 CLI-Gruppen Slice 1**~~ erledigt (PR #126 / `1ee128c`); `run`-Gruppe und harte Diagnose-JSON bleiben Restschuld.
- **PR #69** geschlossen ohne Merge — Pi-Rerun/curl-SDK-Live-Punkte bleiben unbewiesen (nicht Blocker für diesen Bogen).

## Was wahr ist (FINISH 2026-12-02)

- **Spielewiese:** `webagent 0.12.0 (e95de4670)`, SHA-256 `402C2DE9…530FB6F0`, Tag `v0.12.0`.
- **Tag-Drift:** historisch Cargo `0.11.10` vs Tag `v0.11.12` — mit `0.12.0` beendet; ältere Tags bleiben Geschichte.
- **Default-Brain:** CLI/`api serve` Default bleibt `chatgpt`; Ops/Spielewiese nutzt bewusst `--brain auto` (`ensure-bridge.ps1`).
- **Grenzen:** Fernbetrieb/Monitoring No-Go; `run`-Gruppe und Diagnose-JSON-Vereinheitlichung offen; DeepSeek nur manuell.

Status: **FINISH-Bogen geschlossen** (T-1028 + Deploy + `v0.12.0`). Fernbetrieb weiter No-Go (`docs/PRODUCTION_READINESS.md`). Operative Wahrheit: `docs/CURRENT_WORK.md` + `docs/TASKBOARD.json`.
