# GOALS — Nordstern

## G-001 ✅ ABGESCHLOSSEN (12.09.2026, v0.11.3)
> Fertig: Webagent-Rust zu funktionierendem Bazaar-Projekt. Beleg: `docs/proofs/G-001/g001-abschluss-2026-09-12.json`.

## G-002 ✅ ABGESCHLOSSEN (25.11.2026, eng begrenzt)
> Ziel: T-961 live evidence — chatgpt ruft nach einem erfolgreichen Werkzeugaufruf in derselben Sitzung weiter Werkzeuge auf, belegt durch rohe Pi-Transkripte.
>
> Der Eigentümer hat am 2026-11-25 die autonome Fortführung bis zur Endabnahme freigegeben. Unter `docs/proofs/T-961/semantic-denial-retry/` liegen zwei kausale Live-Läufe: Die semantische Werkzeugverweigerung wurde ausgelöst, der einmalige Frisch-Chat-Retry griff, und beide Läufe endeten mit 5/5 echten Werkzeugturns und strict PASS. 14 strict-clean Läufe insgesamt. T-961 ist `done`. Die ursprünglich ebenfalls geforderte Kontozustands-Notiz wurde **nicht** nachgeliefert und keine Kontoeinstellung geändert; die Ursache des Modellverhaltens bleibt nicht isoliert. Andere Fehlerklassen (vorzeitiger Textabschluss, UI-Sendefehler) sind nicht adressiert. Merge, Tag, Release und Deployment sind **nicht** Teil der Abnahme.

## Offene Gates / Produktbogen (Stand 2026-12-12)

- ~~**T-961 / G-002**~~ erledigt (enge Retry-Abnahme; Kontozustandsprüfung bewusst ausgelassen).
- ~~**Terminal-Chat #116**~~ Slices 1–3 (T-1024..T-1026): Viewport, Continuity, Streaming/Cancel, Tool-Status-Leiste. Deferred optional: AgentController-/Bridge-Tool-Events in `webagent chat`, Token-Metriken nur mit echten Backend-Werten, chat/repl/tui vereinheitlichen.
- ~~**T-1027..T-1030 CLI-Cleanup**~~ erledigt (PRs #125–#128).
- ~~**Phase 18 Struktur-Bazaar (T-1031..T-1037)**~~ erledigt (Send/Verify/CLI-Dual-Surface/Diagnose-JSON/tui-benchmark).
- ~~**Phase 19 Struktur-Bazaar (T-1038..T-1045)**~~ erledigt (God-File-Module + Root-Crate-/CLI-run-Design).
- ~~**Phase 20 Root-Crate Extraktion (T-1046..T-1049)**~~ erledigt (Fassade, `webagent-benchmark`, `webagent-controller`).
- ~~**Phase 21 UI-Crate Extraktion (T-1050..T-1052)**~~ erledigt (PRs #163/#165/#167; Anweisung bleibt in `docs/arch/STRUCTURE_BAZAAR.md`). F-jobs bleibt off-board.
- ~~**Phase 22 Follow-ups (T-1053..T-1057)**~~ erledigt (Board: alle `done`, Stand 2026-12-08+).
- **PR #69** geschlossen ohne Merge — Pi-Rerun/curl-SDK-Live-Punkte bleiben unbewiesen (nicht Blocker für diesen Bogen).

## Was wahr ist (Hygiene 2026-12-12)

- **Spielewiese / Release:** operative Wahrheit nur in `docs/CURRENT_WORK.md` (aktuell v0.12.12-Linie); SHA/Commit dort nachmessen, nicht hier einfrieren.
- **Board:** `docs/TASKBOARD.json` hat keine offenen Tasks (`as_of` kann hinterherhinken; Statuszellen zählen).
- **Tag-Drift:** historisch Cargo `0.11.10` vs Tag `v0.11.12` — mit `0.12.0` beendet; ältere Tags bleiben Geschichte. Patch-Lücke `v0.12.11` (Sprung 0.12.10→0.12.12) ist bewusst/historisch, kein fehlendes Asset.
- **Default-Brain:** CLI/`api serve` Default bleibt `chatgpt`; Ops/Spielewiese nutzt bewusst `--brain auto` (`ensure-bridge.ps1`).
- **Grenzen:** Fernbetrieb/Monitoring No-Go; DeepSeek nur manuell.

Status: **FINISH-Bogen und Struktur-Bazaar Phase 18–22 auf dem Board geschlossen**. Produktarbeit läuft über Releases/`CURRENT_WORK` (Launcher-Linie), nicht über freie Phase-21-Claims. Fernbetrieb weiter No-Go (`docs/PRODUCTION_READINESS.md`). Operative Wahrheit: `docs/CURRENT_WORK.md` + `docs/TASKBOARD.json`.
