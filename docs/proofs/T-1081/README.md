# Beleg T-1081 — `repl/mod.rs` zerlegen (Loop / Commands / History / Completion)

## Aufgabe

`crates/webagent-tui/src/repl/mod.rs` (~1194 LOC) verhaltenstreu in fokussierte Module unter `repl/` splitten, Produktionsteile ideal < 1000 Zeilen, kein Verhalten/API-Bruch an der REPL.

## Durchgeführte Änderungen (Branch `refactor/T-1081-repl-modules`, Basis `master`)

Aus `repl/mod.rs` extrahiert (reine Moves, keine Logikänderung):

| Datei | Inhalt | LOC nachher |
|---|---|---:|
| `repl/mod.rs` | Modul-Wurzel + Re-exports (`run_repl`, `parse_slash_command`, `ReplAction`, `SlashCommand`, `run_play`, `isolated_query`, `PersistentQueryPool`, `TURN_CANCELLED`) | 34 |
| `repl/session.rs` | `ReplSession`, `SessionStats`, Sitzungs-/Brain-Zustand (`new`, `start_brain`, `stop_brain`, `shutdown`, `state_label`) | 145 |
| `repl/banner.rs` | `print_banner`, `print_help`, `print_whoami`, `print_score`, `print_canary`, `print_summary` | 204 |
| `repl/slash.rs` | Slash-Dispatch `handle_line` / `handle_slash` plus `/wiki` / `/goal` (Seiteneffekte) | 436 |
| `repl/run.rs` | REPL-Hauptschleife `run_repl` + `show_welcome` | 114 |
| `repl/history.rs` | `/memory` / `/remember` / `/forget` über `MemoryStore` (Persistenz/Suche) | 62 |
| `repl/completion.rs` | Reserviert: Tab-Vervollständigungskandidaten (noch nicht an Line-Editor angebunden, Verhalten unverändert) | 90 |
| `repl/commands.rs` | Unveränderter Parser; Parser-Tests aus `mod.rs` hierher mitgezogen | 863 |

Unverändert ausgelagerte Teile (vorher schon vorhanden): `autonomous.rs` (540), `pool.rs` (716), `play.rs` (7), `text.rs` (210).

Hinweis Dateiname: `loop` ist ein Rust-Keyword; die REPL-Hauptschleife lebt daher in `run.rs` statt `loop.rs`.

## LOC Vergleich

- **Vorher:** `repl/mod.rs` = **1194 LOC** (Monolith, inklusive Tests)
- **Nachher:** `repl/mod.rs` = **34 LOC**; alle weiteren Produktionsdateien unter 1000 LOC (Größte: `commands.rs` 863 incl. Tests, `slash.rs` 436)
- Insgesamt `repl/`: **3421 LOC** (vorher `mod.rs` 1194 + `commands.rs` 569 + `autonomous.rs` 539 + `pool.rs` 716 + `play.rs` 7 + `text.rs` 210 = 3235; Zuwachs durch mitgezogene/verschobene Tests und Kommentare, keine neue Produktionslogik)

## Tests

Alle Tests mitgezogen/verschoben, keine gelöscht:

- Parser-Tests (`parse_slash_commands`, `parse_model_is_switch_alias`, `parse_goal_and_swarm`, `parse_autoresearch`, `parse_autoresearch_self`, `parse_wiki`, `parse_score`, `parse_canary`, `repl_action_roundtrip`) aus `repl::mod` → `repl::commands::tests`
- `session_summary_formatting` (`SessionStats`, `fmt_duration`, `fmt_est_tokens`) → `repl::session::tests`
- Neue Tests für `repl::completion::tests::complete_slash`

`cargo test -p webagent-tui --locked repl::`: **27 passed, 0 failed**.

## Format / Lint

- `rustfmt --edition 2021 --check` auf `crates/webagent-tui/src/repl/*.rs`: sauber
- `cargo clippy -p webagent-tui --locked --no-deps --all-targets -- -D warnings`: sauber (Exit 0)
- `git diff --check`: sauber (keine Leerzeichen-Fehler)

## API / Verhalten

Keine öffentlichen API-Änderungen: `webagent::repl::run_repl`, `webagent::repl::parse_slash_command`, `webagent::repl::commands::*` etc. bleiben erhalten (`src/main.rs`, `tui.rs`, `chat_tui.rs`, `chat_agent.rs`, `research.rs` nutzen sie unverändert weiter). `cargo check -p webagent-tui --locked`: grün.

## Offenes

Die vorbestehenden Test-Ziel-Fehler im Arbeitsbaum (`chat_tui`, `brain_grid`, `brain_wall` benötigen `test-support`/`test`-Cfg; `cargo test -p webagent-tui --locked` ohne `--features test-support` war bereits vor T-1081 rot) sind nicht Teil dieses Refactorings und nicht durch T-1081 verursacht.
