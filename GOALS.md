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
- **PR #69** geschlossen ohne Merge — Pi-Rerun/curl-SDK-Live-Punkte bleiben unbewiesen (nicht Blocker für diesen Bogen).
- **Semver:** `Cargo.toml` bleibt `0.11.10`; GitHub-Tag `v0.11.12` zeigt auf älteren Release-Commit. Spielewiese-Deploys tragen Commit-SHA in `--version` und werden ohne Cargo-Bump nachgezogen — bewusst, kein Drift-Bug.

Status: **Terminal-Chat-Bogen abgeschlossen** (nach Merge T-1026). Fernbetrieb/Monitoring weiter No-Go (`docs/PRODUCTION_READINESS.md`). Operative Wahrheit: `docs/CURRENT_WORK.md` + `docs/TASKBOARD.json`.
