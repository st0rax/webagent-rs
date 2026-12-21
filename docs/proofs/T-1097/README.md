**Referenz:** T-1097 — Doctor-Modultrennung: `doctor.rs` -> `doctor/{mod,check,infer,locks,recovery,run_all,runs,tests}.rs`.

**Status:** `done` auf `master` via PR #270 (Merge-Commit `e4f2cea`); PR #271 schließt T-1097.

**Commit:** `82760a7` (T-1097/PR #270 head; Clippy-Fix `7417988`). PR #270 merged as `e4f2cea`; PR #271 schließt T-1097.

**WIP-Basis:** `9ab017c` + `5a2a00c` + `59c66d0` + `79449bb` aus dem T-1089-WIP (`0314fa4`). Diff gegen `master` `9606110`: 9 Dateien, 1.638 Zeilen neu, 1.579 gelöscht. `doctor.rs` (1.579 Zeilen) wird gelöscht; `doctor/mod.rs` (28), `check.rs` (92), `infer.rs` (101), `locks.rs` (62), `recovery.rs` (64), `run_all.rs` (168), `runs.rs` (184) und `tests.rs` (939) werden neu. Öffentliche Pfade (`crate::doctor::*`, `webagent::doctor::*`, `webagent_core::doctor::*`) bleiben unverändert; die Unit-Tests aus `doctor/tests.rs` sind wieder da.

**Änderung:** `doctor/mod.rs` definiert `pub(crate) type RunMetaLoader<'a>`; `runs.rs`, `infer.rs` und `run_all.rs` nutzen den gemeinsamen Alias. Das behebt den Clippy `type_complexity` aus dem Modulwechsel; Signatur und Verhalten bleiben gleich.

**Bewusst NICHT übernommen:** `9ab017c:Cargo.toml` (alt 0.12.30/platform defaults), die unrelated `config/mod.rs`-Änderung (entfernt `generation_trace_enabled`/`with_test_data_dir` aus den Re-Exports), Android-PoC, Chat-Skripte, Docs und der Rest des 98-Dateien-WIP. Der Doctor-Split ist nur der Modulwechsel.

**Verifikation:** PR-#270-CI (Linux/Windows Full Features, aarch64, dependency audit) für den gesamten Suite-Lauf; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain. Der Clippy `type_complexity` aus dem Modulwechsel ist durch den Shared `RunMetaLoader`-Alias behoben. Der Nachweis ist der CI-Lauf; die Modultrennung selbst ist reines Refactoring ohne Verhaltensänderung.

**Grenzen:** Doctor-Modultrennung only; kein Full-WIP-Merge, kein Cargo.toml-/config-Modifikation, kein Android-/Chat-/Docs-Umfang, kein Feature-/Release-/Deploy.

**Abschluss:** PR #270 merged as `e4f2cea`; PR #271 schließt T-1097 `done`. Der Clippy `type_complexity` war über den Shared `RunMetaLoader`-Alias behoben; der Windows-Lauf aus PR #270 war nach Re-Run grün (unabhängiger worker_pool-Flake). Nächste Aktion: PR #271 reviewen/mergen; danach T-1098 (Android-PoC) oder T-1102 (T-1082) als nächste Komponente.
