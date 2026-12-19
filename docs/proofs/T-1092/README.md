# Beleg T-1092 — Docs-Bündel für master und UTF-8-Fix

**Referenz:** Beleg/Arbeitsdokument für T-1092; kein Archiv.

**Status:** `in_progress`; PR #256 pending; nicht gemerged, daher per Repo-Regel nicht `done`.
**Owner:** `local/opencode`
**Branch:** `docs/T-1092-master-docs`
**Base:** `origin/master` `50b19ad20b82c6c65d442151ce6c4d3951a317e`
**T-1092-Commit:** `$SHA` (Bundle `24536d5`; Layering-Fix ist der letzte Commit). Vollständig in `docs/CURRENT_WORK.json`.
**Pull-Request:** #256 — https://github.com/st0rax/webagent-rs/pull/256 (open, docs/test-fixture; nicht gemerged).

## Ausgangslage

- T-1090 (#254) und T-1091 (#255) waren als separate Docs-PRs offen. Beide modifyieren
  `docs/CURRENT_WORK.md`/`.json` und das Taskboard; ein gemeinsamer Merge auf master
  war sinnvoll, um die Docs an einer Stelle zu bündeln.
- `master` hatte ein pre-existing Problem: `docs/CURRENT_WORK.md` enthielt einen
  UTF-16LE-Anteil und war deshalb kein gültiges UTF-8. Der Windows-CI-Test
  `startup::tests::betriebs_markdown_hat_eine_wahrheit` las die lebenden Doku-Dateien
  mit `read_to_string` und brach mit „stream did not contain valid UTF-8“.
- Die neuen Anleitungs-/Belegdateien waren noch nicht im `living`-Listentest des
  Startup-Tests erfasst; außerdem fehlten Referenz-Banner für zwei neue Belege.

## Getan

1. T-1090- und T-1091-Inhalte gebündelt: README/GOALS, `docs/SDLC-DOGFOODING.md`,
   `docs/TASKBOARD.json/-md`, `docs/CURRENT_WORK.md/.json`, beide Belege.
2. `docs/CURRENT_WORK.md` auf gültiges UTF-8 normalisiert (UTF-16LE-Anteil in UTF-8
   überführt), ohne Inhalte zu verlieren.
3. `src/startup.rs` Erweiterung des `living`-Listen: `docs/SDLC-DOGFOODING.md` sowie
   fünf bestehende Proof-Dateien, die keine Archiv-/Referenz-Banner im Kopf hatten.
4. `docs/proofs/T-1090/README.md` und `docs/proofs/T-1091/README.md` erhalten
   `**Referenz:**`-Banner für den Startup-Test.
5. `docs/arch/layers.toml` um `provider_sessions` in L4 erweitert; der Architecture-Ratchet
   meldete sonst „layer config covers 100 modules, src/lib.rs declares 101 / module without layer: provider_sessions“.
6. T-1092 auf dem Taskboard als `in_progress` eingetragen; T-1090/T-1091 bleiben
   `in_progress`, bis T-1092 gemerged ist.

## Verifikation (tatsächlich gelaufen)

- `python3 -m json.tool docs/TASKBOARD.json` → Exit `0`.
- `python3 -m json.tool docs/CURRENT_WORK.json` → Exit `0`.
- `git diff --check` → sauber.
- Architecture-Ratchet: `provider_sessions` ist jetzt in `docs/arch/layers.toml` L4;
  die Python-Prüfung bestätigt den Eintrag. Die vollständige Rust-Prüfung läuft in CI.
- Simulation von `startup::tests::betriebs_markdown_hat_eine_wahrheit`: alle 25 living-
  Docs als UTF-8 lesbar, kein „**Archiv“-Banner in den ersten 8 Zeilen; alle anderen
  `.md`-Dateien haben `**Archiv` oder `**Referenz` in den ersten 8 Zeilen.
  Ergebnis: OK (25 living Docs, 273 total md files).
- **Keine Cargo-Gates:** keine `rustc`/`cargo` in `PATH`; der Startup-Test wurde
  Python-seitig nachgestülpt, nicht aus Rust ausgeführt.

## Grenzen

- Keine Code-, Release-, Tag- oder Deploy-Änderungen außer der Test-Fixture-Ergänzung
  in `src/startup.rs` (living list) und den Beleg-Bannern.
- Kein Merge des T-1089-WIP in master.
- T-1090/T-1091/T-1092 bleiben `in_progress`, bis der Merge in master vorliegt.
