> **Referenz:** historischer Harness-Beleg aus 2026-12-13 (Archiv/Referenz, kein aktiver Betriebsstaat).

# Harness-Fix: Datei-Roots für Worktrees (2026-12-13)

**Auslöser:** Dogfooding-Lauf 2026-12-12/13. Der Coder sollte in
`C:/Users/lonov/webagent-rs-atomic-save` arbeiten (Branch
`feat/atomic-save-run-store`). `edit`/`write` verweigerten den Worktree, weil
`current_workspace_root()` genau einen Root kannte (das Haupt-Repo). Der Coder
wich auf `bash` aus (ungeprüft) und kopierte Zieldateien als `tmp_*.rs` in den
Repo-Root — genau der Dreck, den die Abnahme „working tree clean" verbietet.

**Befund:** Die Sperre prüfte die *Schreibweise* (`..` verboten) statt das
*Ziel*, und sie bewachte ein Grundstück statt des eigenen Geländes. Ein
Worktree desselben Repos ist kein Fremdgebiet; `C:\Windows` bleibt es.

## Änderung

| Datei | Änderung |
|---|---|
| `crates/webagent-core/src/file_actions.rs` | `allowed_workspace_roots()` = Haupt-Repo + registrierte Git-Worktrees (aus `<repo>/.git/worktrees/*/gitdir`, ohne Prozessaufruf) + `WEBAGENT_EXTRA_ROOTS` (`;`-getrennt). `ensure_inside_any`, `resolve_existing_any`, `resolve_new_any`, `read_text_in_roots`, `apply_edit_in_roots`, `apply_write_in_roots`. `..` ist erlaubt; geprüft wird das kanonisierte Ziel. |
| `crates/webagent-core/src/tool_runner.rs` | `ManagedToolRunner` hält `roots: Vec<PathBuf>` statt `workspace: PathBuf`; `new()` nutzt `allowed_workspace_roots()`, `with_roots()` für Tests. Containment-Deny der Datei-Tools wird an die Shell-Policy gemeldet. |
| `crates/webagent-core/src/shell_policy.rs` | Umweg-Erkennung über Werkzeugwechsel: `remember_file_tool_denial()` setzt einen Marker; `is_circumventing()` markiert anschließende Datei-mutierende Shell-Befehle (`copy`, `Set-Content`, `>`, `Out-File`, …) im Audit als `circumvented: true`. |
| `crates/webagent-api/src/agent_tools.rs` | Tool-Beschreibungen nennen die erlaubten Roots explizit, damit das Brain gar nicht erst auf die Shell ausweicht. |
| `crates/webagent-webui/src/launcher.rs` | Retry-Gate: dieselbe Aufgabe an denselben Worker wird nach zwei Versuchen mit blockierter Antwort verweigert („berichten/eskalieren statt Kontingent verbrennen"). |
| `crates/webagent-core/src/brain_limits.rs` | Kompilierfehler `pub(crate) pub(crate) fn write_atomic` → `pub(crate) fn` (Artefakt eines früheren Halb-Edits, Semantik unverändert). |

## Verifikation

- `cargo check --workspace --all-targets` → grün.
- `cargo test -p webagent-core --lib` → **684 passed, 0 failed**.
- Neue Tests:
  - `file_actions_allow_parent_traversal_inside_root`
  - `file_actions_reject_parent_traversal_that_escapes_root`
  - `file_actions_allow_second_root_but_not_foreign_dir`
  - `tool_runner::second_root_is_writable_but_foreign_dir_is_not`
  - `shell_policy::file_tool_denial_marks_shell_copy_as_circumvention`
  - `shell_policy::shell_file_mutation_heuristic_sees_writes_not_reads`
  - `launcher::dispatch_gate_stops_third_identical_blocked_task`
  - `launcher::dispatch_gate_allows_retry_after_progress`
- `cargo test -p webagent-webui --lib dispatch_gate` → 2 passed.

## Grenzen (bewusst offen)

- Die Shell bleibt generisch offen (By-Design, Single-User-Local-Agent). Das
  Audit markiert Umwege, es blockiert sie nicht.
- Der Datei-Root-Fix wirkt erst nach Neustart des laufenden `webagent.exe`
  (Binary-Rebuild + Deploy). Der Lauf von 12-12 lief noch mit der alten Sperre.
- `circumvented` ist eine Heuristik (±60 s Fenster), keine forensische Wahrheit.
