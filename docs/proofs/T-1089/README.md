**Referenz:** T-1089 — Test-Organisation; nicht der Projekteinstieg.

# Beleg T-1089 — Test-Organisation: Integration-Tests in tests/ verschieben

**Triage-Status (2026-12-20):** Candidate `424600f` auf `1df0469` (master nach PR #261), Branch `triage/T-1089-test`; PR #262 open, nicht gemerged. Dieser Kandidat enthält nur die Test-Verschiebung, die CI-Anpassung, den minimalen `events.rs`-Compile-Fix und den Proof. Der restliche 98-Dateien-WIP ist **nicht** enthalten. Lokal kein `cargo`-Toolchain; der Nachweis läuft via PR #262/CI. Die Verifikationszahlen unten sind WIP-Historie aus dem alten Snapshot und **kein** grüner Nachweis für diesen Candidate.

## Aufgabe
Alle Integrationstests aus den Crates (`api_bridge/tests.rs`, `controller/tests.rs`,
`webui_tests.rs` etc.) wurden in das workspace-weite `tests/`-Verzeichnis verschoben,
nach Feature gruppiert (`api/`, `controller/`, `webui/`). Cargo-Workspace-Test-Targets
werden über `cargo test --workspace` ausgeführt. Crate-interne Test-Module
(`#[cfg(test)]` Unit-Tests in den Crates) bleiben unangetastet. Keine Test-Logik
geändert, nur verschoben; kein Feature-Flag-Umbau.

## Was verschoben wurde

| vorher | nachher | Inhalt |
|---|---|---|
| `crates/webagent-api/src/api_bridge/tests.rs` | `tests/api/api_bridge.rs` | API-Bridge-Integrationstests (Auth, Routing, Streaming, Katalog, Store, Transport, SSE) |
| `crates/webagent-controller/src/controller/tests.rs` | `tests/controller/controller.rs` | Controller-Integrationstests (Runs, Turns, Sessions) |
| `crates/webagent-webui/src/web_ui_api.rs` (inline `mod tests`) | `tests/webui/web_ui_api.rs` | Web-UI-API-Integrationstests (Sessions, Events, FakeBrain) |
| `crates/webagent-webui/src/web_ui.rs` (inline `mod tests`) | `tests/webui/web_ui.rs` | Web-UI-Integrationstests (eingebettetes HTML, Loopback-Server) |

Die Quelldateien deklarieren die Testmodule nun über `#[path]` in das `tests/`-Verzeichnis:

- `crates/webagent-api/src/api_bridge.rs`: `#[path = "../../../tests/api/api_bridge.rs"]`
- `crates/webagent-controller/src/controller/mod.rs`: `#[path = "../../../../tests/controller/controller.rs"]`
- `crates/webagent-webui/src/web_ui_api.rs`: `#[path = "../../../tests/webui/web_ui_api.rs"]`
- `crates/webagent-webui/src/web_ui.rs`: `#[path = "../../../tests/webui/web_ui.rs"]`

Die Testdateien selbst sind inhaltlich unverändert (keine Assertions gelöscht oder
geschwächt). Ehemalige `tests.rs`-Dateien in den Crates wurden entfernt.

## Nicht verschoben (bleiben crate-intern als Unit-Tests)

Alle `#[cfg(test)]`-Module und -Funktionen, die private Einzelheiten einer Crate
prüfen (z. B. `brain_probe`, `browser/send`, `browser/verify`, `webview_runtime`,
`run_store`, `memory`, `session/service`, `capability`, `shell_policy` usw.), bleiben
in den Crates.

## Verifikation (WIP-Historie, nicht Candidate-Nachweis)

- `cargo test --jobs 1 -p webagent-controller --locked`: **62 passed, 0 failed** (Controller-Tests aus `tests/controller/controller.rs`)
- `cargo test --jobs 1 -p webagent-webui --locked`: **84 passed, 0 failed** (Web-UI-Tests aus `tests/webui/web_ui.rs` + `tests/webui/web_ui_api.rs`)
- `cargo test --jobs 1 -p webagent-api --locked`: **218 passed, 0 failed** (API-Bridge-Tests aus `tests/api/api_bridge.rs`; das Paket enthielt einen vorbestehenden Compilefehler im `#[cfg(test)]`-Code von `crates/webagent-api/src/session/events.rs:329` (direkter Feldzugriff auf eine Enum-Variante, nicht kompilierbar), der `cargo test --workspace` blockierte; mit T-1089 als Zero-Logic-Änderung korrigiert (`if let SessionEvent::Greeting { text } = &event`), damit der Workspace-Testtarget compiliert)
- `cargo fmt --all -- --check`: grün
- `git diff --check`: sauber (keine Leerzeichen-Fehler)
- `cargo test --workspace`: schlägt am vorbestehenden, nicht zu T-1089 gehörenden Build-Bruch fehl:
  1. `webagent-tui` — parallele `chat_tui/`-Aufspaltung eines anderen Mesh-Arbeiters (`chat_tui.rs` entfernt, `chat_tui/` unvollständig, nicht compilierend); ausserhalb des T-1089-Scope, nicht angerührt.
  2. `webagent-api` — der oben genannte vorbestehende `events.rs`-Fehler in `#[cfg(test)]`-Code (wird von CI mit `--lib` nicht kompiliert).
  Beide waren vor dieser Änderung bereits so und sind in `docs/CURRENT_WORK.md` notiert.

## CI

`.github/workflows/ci.yml`: Die Test-Jobs laufen jetzt workspace-weit
(`cargo test --locked --workspace --no-default-features` auf Linux,
`cargo test --locked --workspace` auf Windows), sodass die unter `tests/` liegenden
Integrationstests in der CI ausgeführt werden.

## Branch / PR

Branch: `triage/T-1089-test` (Candidate `424600f`, auf `1df0469` rebased).
Taskboard: `docs/TASKBOARD.json`, Zeile `T-1089` auf `in_progress` / `triage/T-1089-test` / PR #262.
PR: #262 — https://github.com/st0rax/webagent-rs/pull/262 (open, nicht gemerged).
