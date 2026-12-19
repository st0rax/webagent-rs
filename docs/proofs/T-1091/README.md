# Beleg T-1091 — SDLC-Dogfooding-Anleitung für WebAgent-Team + Teamleiter
**Referenz:** Beleg/Arbeitsdokument für T-1091; kein Archiv.

**Status:** `in_progress`; PR pending; nicht gemerged, daher per Repo-Regel nicht `done`.
**Owner:** `local/opencode`
**Branch:** `docs/T-1091-sdlc-dogfooding-guide`
**Base:** `origin/master` `50b19ad20b82c6c65d442151ce6c4d3951a317e`
**T-1091-Commit:** `7d31df0` (vollständig in `docs/CURRENT_WORK.json`).
**Pull-Request:** #255 — https://github.com/st0rax/webagent-rs/pull/255 (open, docs-only; nicht gemerged).
**Bundel:** Diese Inhalte sind in T-1092/PR #256 gebündelt; #255 wird als superseded geschlossen.

## Ausgangslage

- Auf `master` gab es keine vollständige, plattformübergreifende Anleitung für den
  SDLC-Dogfooding-Lauf mit WebAgent-Team und WebAgent-Teamleiter.
- Die WIP-Dateien `sdlc-dogfooding-goal-linux.md` und `goal_aider.md` enthielten die
  Inhalte, aber lokale Windows-/Linux-Pfade, Hostnamen und Betriebssystem-Pflichten.
  Sie gehören nicht blind nach `master`.
- `GOALS.md` auf `master` hatte den G-003-Offen-Abschnitt noch nicht; die Anleitung
  hätte damit auf eine nicht vorhandene Produktdefinition verweisen können.
- `docs/DOGFOODING.md` ist nur ein kleiner Bridge-/Tool-Call-Tutorial; das ist nicht
  die Teamleiter-Orchestrierung. `docs/SWARM-MODEL.md` ist ein anderes Swarm-Modell.

## Getan

1. `docs/SDLC-DOGFOODING.md` neu geschrieben: Zweck/Abgrenzung, verbindliche
   Grundlagen, Rollen (`teamleiter`, Designer, Rust-Coder, Reviewer,
   Acceptance-Agent, Dokumentator, GitHub-Pfleger, Controller, Mensch/Supervisor),
   Phasen 0–10, Dispatch, Parallelität/Schreibrecht, Harness-Regeln (Cap 8,
   Terminalregel, Tracing, keine Endlosschleifen), Gates/Nachweise,
   Fehlerbehandlung/Wiederaufnahme, Abnahme/Abschluss/Publish, kurzer Start,
   Grenzen.
2. Generisch gemacht: keine lokalen absoluten Pfade, keine festen Windows-/Linux-
   Voraussetzungen, Rollen aus der Konfiguration statt Doku, `done` erst nach Merge,
   kein Publish ohne Freigabe, keine `sdlc.md`.
3. `GOALS.md` um den G-003-Offen-Abschnitt mit Verweis auf die Anleitung ergänzt;
   finale Statuszeile auf „schließt G-003 nicht“ korrigiert.
4. `README.md` verweist unter „Contribute“ auf die Anleitung; zusätzlich wurde der vorher kaputte Link `selectors/` auf `crates/webagent-core/selectors/` korrigiert.
5. `docs/TASKBOARD.json`/`docs/TASKBOARD.md` enthalten T-1091 `in_progress` mit
   Branch/Owner; `docs/CURRENT_WORK.md`/`.json` dokumentieren die Welle.
6. Dieser Beleg wird nach Commit/PR mit SHA und PR-Nummer versehen.

## Verifikation (tatsächlich gelaufen)

- Markdown-Linkprüfung der geänderten Dokdateien: OK (lokale Links existieren;
  keine absoluten lokalen Pfade in `docs/SDLC-DOGFOODING.md`).
- `python3 -m json.tool docs/TASKBOARD.json` → Exit `0`.
- `python3 -m json.tool docs/CURRENT_WORK.json` → Exit `0`.
- `git diff --check` → sauber.
- **Keine Cargo-Gates:** Die Umgebung ist Alpine Linux ohne `rustc`/`cargo` in
  `PATH`; es wurden keine `cargo test`/`clippy`/`fmt`-Befehle ausgeführt oder als
  grün gemeldet. Diese Welle hat keine Code-Änderung.

## Grenzen

- Keine Code-, Release-, Tag- oder Deploy-Änderungen.
- Kein Live-Provider-Test ohne Freigabe.
- Die Anleitung ist eine Prozedur, kein Statusbericht; G-003 bleibt offen und der
  SDLC-Lauf ist nicht abgeschlossen.
- T-1091 bleibt `in_progress`, bis PR reviewt und in `master` gemerged ist.
- Der T-1089-WIP wird nicht gemerged und nicht bereinigt.
