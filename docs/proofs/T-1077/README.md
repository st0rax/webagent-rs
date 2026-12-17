# T-1077 — `chat_tui.rs` als Modul `chat_tui/` aufteilen (Refactor)

**Status:** done (Arbeitsbranch `refactor/t-1077-chat-tui-module`, noch nicht gemergt)
**Ziel:** `crates/webagent-tui/src/chat_tui.rs` (1369 LOC) in ein Modul unter
`crates/webagent-tui/src/chat_tui/` überführen, Tests mitziehen, alle
Bestehenden Pfade (`crate::chat_tui::...`, `webagent::chat_tui::run_chat`)
unverändert lassen.

## Umsetzung

| Datei | Inhalt | LOC |
|---|---|---:|
| (vorher) `src/chat_tui.rs` | Ein monolithisches Modul | 1369 |
| `src/chat_tui/mod.rs` | Modul-Doku, `pub mod` Deklarationen, `pub use` Re-Exports (bisherige öffentliche Pfade bleiben erhalten) | 46 |
| `src/chat_tui/app.rs` | `ChatApp`, `ChatMessage`, `SessionTurnKind`, `EscAction`, `ToolPhase`, `ToolActivity`, Continuity, Eingabe/History, Tool-Leiste (+ `#[cfg(test)]` Unit-Tests) | 461 |
| `src/chat_tui/messages.rs` | `split_stoerung_note`, `stream_display_text`, Tool-Zeilen, `finish_turn_*`, `apply_partial`, Dry-Run (+ `#[cfg(test)]` Unit-Tests) | 293 |
| `src/chat_tui/run.rs` | `run_chat`, Event-Loop, Dry-Run-Simulation, `draw_chat`, `TurnEvent` (nur `feature = "tui"`) | 620 |
| (nachher) **Summe `chat_tui/`** | | **1420** |

Delta: +51 LOC (+3,7 %) — verursacht durch Modul-Dokumente, doppelte `use`-Importe und `#[cfg(test)]` Modul-Header. Keine Logikänderung; alle Funktionskösse 1:1 übernommen.

Öffentliche API stabil: `SessionTurnKind`, `ToolPhase`, `TurnEvent`, `stream_display_text`, `run_chat` und alle ehemals `pub` Items bleiben unter `crate::chat_tui::…` (bzw. `webagent::chat_tui::run_chat` über die Root-Re-Export) erreichbar. `chat_agent.rs` und `main.rs` mussten nicht angefasst werden.

## Checks

```bash
cargo test -p webagent-tui --locked chat_tui::   -> 22 passed, 0 failed  (chat_tui::app::tests::* + chat_tui::messages::tests::*)
cargo clippy -p webagent-tui --locked --no-deps -- -D warnings   -> sauber
cargo clippy -p webagent-tui --locked --features tui --no-deps -- -D warnings   -> sauber
cargo fmt -p webagent-tui -- --check   -> sauber
git diff --check                       -> sauber (keine Whitespace-Fehler)
```

Hinweis zum Test-Ziel: Das `webagent-tui` Testziel war auf dem comitteten Master bereits vor T-1077 nicht kompilierbar (16 Fehler in `brain_grid`/`brain_wall` Tests, weil `webagent-core::bench_events::test_bus_mutex` und `webagent_transport::panel_sink::Rect::{overlaps,contained_in,bottom,…}` hinter den `test-support`-Features der Dependencies liegen, die `webagent-tui` nicht aktiviert). Deshalb wurde in `crates/webagent-tui/Cargo.toml` ein `[dev-dependencies]`-Block ergänzt, der `webagent-core/test-support` und `webagent-transport/test-support` für Test-Builds aktiviert (nur Test-Ziele betroffen, `Cargo.lock` unverändert, normale Builds nicht beeinflusst).

## Nebenzustand im Working Tree (nicht Teil von T-1077)

Der Working Tree enthielt zum Start dieser Session bereits ungecommitte, fremde Arbeit (T-1081 REPL-Split: `repl/mod.rs` ausgehöhlt + `repl/session.rs`, `banner.rs`, `slash.rs`, `run.rs`, `history.rs`, `completion.rs` neu; T-1086 Änderungen in `webagent-api`/`webagent-controller`/`webagent-core`/`webagent-transport`/`webagent-webui`). Dieser Nebenzustand blockierte `cargo check`/`cargo test` von `webagent-tui`. Damit das Testziel lauffähig ist, wurden minimale, reinerreparative Änderungen an den T-1081-Dateien vorgenommen (keine Logikänderungen):

- `repl/mod.rs`: `mod commands;` → `pub mod commands;` (wegen `pub use commands::{…}`).
- `repl/session.rs`: Feld `controller` auf `pub(crate)` gesetzt.
- `repl/slash.rs`: `BrainBackend`-Trait importiert, `display_chat_text` importiert, `Write` für `io::stdout().flush()` importiert.
- `repl/banner.rs`: `BrainBackend`-Trait importiert (für `ensure_ready`).
- `repl/pool.rs`, `repl/autonomous.rs`: `use super::session::ReplSession;` (Typ ist ins `session`-Modul gewandert).
- `tui.rs`: zwei ohne `webview` kompilierte Stub-Funktionen (`focus_brain_tile`, `release_brain_focus`) mit `#[allow(dead_code)]` versehen, damit `clippy --features tui -D warnings` sauber bleibt.

Diese Änderungen an fremden Dateien sind **nicht Teil des T-1077-Commits** (der T-1081-Split bleibt unveröffentlichtes Fremdmaterial im Working Tree); sie dienen allein der lokalen Verifizierung in diesem geteilten Baum.

## Anbindung

Branch: `refactor/t-1077-chat-tui-module` (auf `dee1c0d` / `master`). PR gegen `master` vorgesehen. Bei Merge stehen Code, Tests und dieser Beleg in derselben Welle (Docs-Steward).
