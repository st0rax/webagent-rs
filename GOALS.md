# GOALS — Nordstern

## G-001 ✅ ABGESCHLOSSEN (12.09.2026, v0.11.3)
> Fertig: Webagent-Rust zu funktionierendem Bazaar-Projekt. Beleg: `docs/proofs/G-001/g001-abschluss-2026-09-12.json`.

## G-002 ✅ ABGESCHLOSSEN (25.11.2026, eng begrenzt)
> Ziel: T-961 live evidence — chatgpt ruft nach einem erfolgreichen Werkzeugaufruf in derselben Sitzung weiter Werkzeuge auf, belegt durch rohe Pi-Transkripte.
>
> Der Eigentümer hat am 2026-11-25 die autonome Fortführung bis zur Endabnahme freigegeben. Unter `docs/proofs/T-961/semantic-denial-retry/` liegen zwei kausale Live-Läufe: Die semantische Werkzeugverweigerung wurde ausgelöst, der einmalige Frisch-Chat-Retry griff, und beide Läufe endeten mit 5/5 echten Werkzeugturns und strict PASS. 14 strict-clean Läufe insgesamt. T-961 ist `done`. Die ursprünglich ebenfalls geforderte Kontozustands-Notiz wurde **nicht** nachgeliefert und keine Kontoeinstellung geändert; die Ursache des Modellverhaltens bleibt nicht isoliert. Andere Fehlerklassen (vorzeitiger Textabschluss, UI-Sendefehler) sind nicht adressiert. Merge, Tag, Release und Deployment sind **nicht** Teil der Abnahme.

## Offene Gates / Produktbogen (Stand 2026-12-06)

- ~~**T-961 / G-002**~~ erledigt (enge Retry-Abnahme; Kontozustandsprüfung bewusst ausgelassen).
- ~~**Terminal-Chat #116**~~ Slices 1–3 (T-1024..T-1026): Viewport, Continuity, Streaming/Cancel, Tool-Status-Leiste. Deferred optional: AgentController-/Bridge-Tool-Events in `webagent chat`, Token-Metriken nur mit echten Backend-Werten, chat/repl/tui vereinheitlichen.
- ~~**T-1027..T-1030 CLI-Cleanup**~~ erledigt (PRs #125–#128).
- ~~**Phase 18 Struktur-Bazaar (T-1031..T-1037)**~~ erledigt (Send/Verify/CLI-Dual-Surface/Diagnose-JSON/tui-benchmark).
- ~~**Phase 19 Struktur-Bazaar (T-1038..T-1045)**~~ erledigt (God-File-Module + Root-Crate-/CLI-run-Design).
- ~~**Phase 20 Root-Crate Extraktion (T-1046..T-1049)**~~ erledigt (Fassade, `webagent-benchmark`, `webagent-controller`).
- **Phase 21 UI-Crate Extraktion (T-1050..T-1052):** Board + Anweisung `docs/arch/STRUCTURE_BAZAAR.md`. Freie Claims nach T-1050: `webagent-webui` (T-1051), `webagent-tui` (T-1052). F-jobs bleibt off-board. Bazaar-Regeln unverändert: ein Task, ein Branch, DoD+Proof.
- **PR #69** geschlossen ohne Merge — Pi-Rerun/curl-SDK-Live-Punkte bleiben unbewiesen (nicht Blocker für diesen Bogen).

## Was wahr ist (FINISH 2026-12-02 + Board 2026-12-06)

- **Spielewiese:** zuletzt dokumentiert unter Deploy-Einträgen in `docs/CURRENT_WORK.md` (v0.12.0-Linie); SHA/Commit dort nachmessen, nicht hier einfrieren.
- **Tag-Drift:** historisch Cargo `0.11.10` vs Tag `v0.11.12` — mit `0.12.0` beendet; ältere Tags bleiben Geschichte.
- **Default-Brain:** CLI/`api serve` Default bleibt `chatgpt`; Ops/Spielewiese nutzt bewusst `--brain auto` (`ensure-bridge.ps1`).
- **Grenzen:** Fernbetrieb/Monitoring No-Go; UI-Crate-Extraktion jetzt als Phase-21-free-Tasks; DeepSeek nur manuell.

Status: **FINISH-Bogen v0.12.0 geschlossen**; **Struktur-Bazaar Phase 21 offen** für freiwillige Claims. Fernbetrieb weiter No-Go (`docs/PRODUCTION_READINESS.md`). Operative Wahrheit: `docs/CURRENT_WORK.md` + `docs/TASKBOARD.json`.
