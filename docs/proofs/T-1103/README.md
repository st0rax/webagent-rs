**Referenz:** T-1103 — Taskboard-Invariante: Branch-Prefix `feat` erlauben (T-1059).

**Status:** `done` auf `master` via PR #263 (Merge-Commit `c23cf54`); PR #262 schließt nur den T-1103-Status.

**Commit:** `3e72be5` (T-1103-Commit); PR #263 merged as `c23cf54`; PR #262 closes T-1103.

**Fund:** `crates/webagent-core/src/taskboard.rs` erlaubt in `PREFIXES` nur `feature`, `fix`, `docs`, `chore`, `refactor`, `test`. Der historische Task T-1059 trägt `feat/T-1059-launcher-grok-bot`; der Full-Test `taskboard_invarianten_halten` schlägt daher mit „unbekannter Branch-Praefix in 'feat/T-1059-launcher-grok-bot'" fehl. Der Fehler ist pre-existiert und nicht durch T-1089 verursacht.

**Änderung:** `"feat"` zu `PREFIXES` addieren; Test/Kommentar aktualisieren. Keine Änderung an T-1059 oder seinem Branch.

**Verifikation:** PR-#263-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1096 in_progress auf diesem Basis-Board (Done-Status kommt über T-1089/PR #262).

**Abschluss:** PR #263 merged as `c23cf54`; PR #262 schließt T-1103 `done`. Nächste Aktion: PR #262 Re-Run (T-1089) und danach T-1089-Done.
