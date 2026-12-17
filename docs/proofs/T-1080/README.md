# Beleg T-1080 — `src/commands/ui.rs` zerlegen (Server / Assets / WebSocket / Handlers)

## Aufgabe

| Feld | Wert |
|---|---|
| ID | T-1080 |
| Titel | commands/ui.rs zerlegen (Server / Assets / WebSocket / Handlers) |
| Typ | refactoring |
| Phase | 23 |
| Branch | `refactor/T-1080-commands-ui-modules` |
| Basis | `master` (origin/master) |
| Ziel-PR | gegen `master` |

## Was getan wurde

`src/commands/ui.rs` (1203 LOC) wurde verhaltenstreu in fokussierte Module unter
`src/commands/ui/` aufgeteilt. Keine aenderung an CLI-Dispatchern (`src/main.rs`
ruft unverändert `commands::ui::{cmd_*, ...}` auf), keine Verhaltens-/API-Aenderung,
kein Feature-Flag-Umbau, kein `web_ui.rs`- oder `launcher.rs`-Split.

### Neue Dateien

| Datei | LOC | Inhalt |
|---|---:|---|
| `src/commands/ui/mod.rs` | 27 | Moduldoku + Re-Exporte (erhaelt `pub mod ui;` in `src/commands/mod.rs` gueltig) |
| `src/commands/ui/handlers.rs` | 318 | Kommando-Einstiegspunkte: `cmd_wall`, `cmd_section`, `cmd_mode`, `cmd_menu`, `cmd_toggle`, `cmd_model` (+ `record_menu_proof`) |
| `src/commands/ui/capture.rs` | 277 | Screenshots + Oberflaechen-Survey: `cmd_shot`, `cmd_survey`, `write_ui_options` |
| `src/commands/ui/probe.rs` | 507 | Oberflaechen-Probe: `cmd_probe` + `brain_id_from_url` + `selectors_from_proposals` |
| `src/commands/ui/quests.rs` | 119 | Capability-Level-Anzeige: `cmd_quests`, `level_bar` |
| **Produktion gesamt** | **1248** | alle Dateien < 1000 LOC (Ziel: ideal <1000 pro Datei) |

Die Mehraenderung von 1203 -> 1248 LOC entsteht durch die Modul-Dokumentation;
Produktionslogik und Kommentare der Befehle wurden 1:1 uebernommen.

### Tests mitgezogen

Die 4 Unit-Tests aus `src/commands/ui.rs` wurden an das getestete Code verteilt
(keine Aenderung an Assertions/Abdeckung):

- `src/commands/ui/probe.rs`: `brain_id_wird_aus_url_abgeleitet`,
  `brain_id_aus_url_wird_sanitisiert`, `selectors_from_proposals_sammelt_schluessel`
- `src/commands/ui/capture.rs`: `survey_schreibt_ui_options_nur_dazu`

Testpfad bleibt `commands::ui::*` (unverändert abrufbar).

### Geloescht

- `src/commands/ui.rs` (1203 LOC)

`src/commands/mod.rs` brauchte keine Aenderung: `pub mod ui;` loest nun auf
`src/commands/ui/mod.rs` auf.

## Verifikation

```
cargo test --locked commands::ui::
    test result: ok. 4 passed; 0 failed; 0 ignored
```

Einzeltests:
- `commands::ui::probe::tests::brain_id_wird_aus_url_abgeleitet ... ok`
- `commands::ui::probe::tests::brain_id_aus_url_wird_sanitisiert ... ok`
- `commands::ui::probe::tests::selectors_from_proposals_sammelt_schluessel ... ok`
- `commands::ui::capture::tests::survey_schreibt_ui_options_nur_dazu ... ok`

Format / Lint:
- `rustfmt --check src/commands/ui/*.rs` — sauber
- `cargo clippy -p webagent --no-deps --all-targets -- -D warnings` — sauber (keine neuen Warnungen im geänderten Code)
- `git diff --check` — sauber

### Hinweis zur Bauumgebung

Der Arbeitsbaum enthielt zu Beginn dieses Tasks bereits nicht committete,
zwischenlagerte Refactorings anderer Mesh-Aufgaben (u.a. `doctor/` vs
`doctor/mod.rs` Ambiguität in `webagent-core`, unvollständiger `chat_tui/`
Split in `webagent-tui`, Test-Umzug in `webagent-webui`), durch die der
Workspace zum Zeitpunkt des Tasks nicht kompilierte. Um T-1080 lokal
verifizieren zu können, wurden diese fremden Stellen vorübergehend und
byte-identisch rückgängig bar überbrückt (u. a. `doctor.rs` temporär beiseite
geschoben, `chat_tui`-Importe angepasst) und **vor dem Commit exakt in den
Vor-Task-Zustand zurückgeführt**. Der Commit von T-1080 enthält keine
Dateien außerhalb von `src/commands/ui/`, `docs/TASKBOARD.{json,md}`,
`docs/CURRENT_WORK.md` und `docs/proofs/T-1080/`. Die LOC-/Test-/Lint-Angaben
beziehen sich auf den mit diesen vorübergehenden Überbrückungen grün
verifizierten Stand; der refaktorisierte Code selbst ist von den fremden
Brüchen unabhaengig.

## LOC vorher / nachher

| Messgröße | Vorher | Nachher |
|---|---:|---:|
| `src/commands/ui.rs` | 1203 | entfallen |
| `src/commands/ui/*` (Produktion) | — | 1248 |
| Max. eine Produktionsdatei | 1203 | 507 (`probe.rs`) |
| Unit-Tests `commands::ui::` | 4 | 4 (unverändert, umverteilt) |

## Nächste Schritte

- PR gegen `master` öffnen (Branch `refactor/T-1080-commands-ui-modules`).
- Nach Merge: `done` + `done_at` im TASKBOARD für T-1080 setzen.