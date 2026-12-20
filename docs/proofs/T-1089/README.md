**Referenz:** T-1089 — Test-Organisation; nicht der Projekteinstieg.

# Beleg T-1089 — Test-Organisation: Integration-Tests in tests/ verschieben

**Triage-Status (2026-12-20):** Functional candidate `424600f` auf `1df0469` (master nach PR #261), Branch `triage/T-1089-test`; PR #262 open, nicht gemerged. Dieser PR enthält die Test-Verschiebung, die CI-Anpassung und den Proof; ein Fixup-Commit entfernt den T-1082-abhängigen Greeting-Test/Variant, damit T-1089 unabhängig bleibt. Der Branch merged zudem T-1103 (#263, `c23cf54`), T-1104 (#264, `9eca864`), T-1105 (#265, `344aad3`), T-1106 (#266, `7dd27ef`) und T-1107 (#267, `4618d5c`), damit die Prefix-Fixes, die claimed-only-Invariante, der `in_progress`-Statusarm und die `done_at`-Rekoniliation für den Taskboard-Test enthalten sind. Der restliche 98-Dateien-WIP ist **nicht** enthalten. Lokal kein `cargo`-Toolchain; der Nachweis läuft via PR #262/CI. Die Verifikationszahlen unten sind WIP-Historie aus dem alten Snapshot und **kein** grüner Nachweis für diesen Candidate.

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
- Kein `events.rs`-Fix in diesem Kandidaten: Der Greeting-Test/Variant gehört zu T-1082 und wurde bewusst nicht übernommen. Der API-Bridge-Test läuft nach dem Move aus `tests/api/api_bridge.rs`.
- `cargo fmt --all -- --check`: grün
- `git diff --check`: sauber (keine Leerzeichen-Fehler)
- `cargo test --workspace`: schlägt am vorbestehenden, nicht zu T-1089 gehörenden Build-Bruch fehl:
  1. `webagent-tui` — parallele `chat_tui/`-Aufspaltung eines anderen Mesh-Arbeiters (`chat_tui.rs` entfernt, `chat_tui/` unvollständig, nicht compilierend); ausserhalb des T-1089-Scope, nicht angerührt.
  2. `webagent-api` — in der alten WIP-Historie ein `events.rs`-Testfehler; der Greeting-Test/Variant ist T-1082 und nicht Teil dieses Kandidaten.
  Beide waren vor dieser Änderung bereits so und sind in `docs/CURRENT_WORK.md` notiert.

## CI

`.github/workflows/ci.yml`: Die Test-Jobs laufen jetzt workspace-weit
(`cargo test --locked --workspace --no-default-features` auf Linux,
`cargo test --locked --workspace` auf Windows), sodass die unter `tests/` liegenden
Integrationstests in der CI ausgeführt werden.

## Branch / PR

Branch: `triage/T-1089-test` (Candidate `424600f`, auf `1df0469` rebased, merges mit T-1103 `#263`/`c23cf54`, T-1104 `#264`/`9eca864`, T-1105 `#265`/`344aad3`, T-1106 `#266`/`7dd27ef` und T-1107 `#267`/`4618d5c`).
Taskboard: `docs/TASKBOARD.json`, Zeile `T-1089` auf `in_progress` / `triage/T-1089-test` / PR #262; T-1103 `done` via PR #263.
PR: #262 — https://github.com/st0rax/webagent-rs/pull/262 (open, nicht gemerged).
