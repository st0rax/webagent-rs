**Referenz:** T-1104 — Taskboard-Invariante: legacy done/master-Branch erlauben (T-1060).

**Status:** `done` auf `master` via PR #264 (Merge-Commit `9eca864`); PR #262 schließt nur den T-1104-Status.

**Commit:** `706835c` (T-1104-Commit); PR #264 merged as `9eca864`; PR #262 closes T-1104.

**Fund:** Nach T-1103 (`feat`) schlägt `taskboard_invarianten_halten` jetzt an T-1060 fehl: T-1060 ist `done` mit Branch `master` (direkt auf master abgeschlossen, kein Feature-Branch). Der Check verlangt für alle claimed/done mit claimed_at ab CUTOFF einen Prefix; `master` hat keinen.

**Änderung:** Für `status == "done" && branch == "master"` den Prefix-Check überspringen (historischer Master-Abschluss). Neue Claims mit `master` bleiben verboten, weil sie nicht `done` sind. Keine Änderung an T-1060 oder seinem Branch.

**Verifikation:** PR-#264-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1103 done.

**Abschluss:** PR #264 merged as `9eca864`; PR #262 schließt T-1104 `done`. Nächste Aktion: PR #262 Re-Run (T-1089) und danach T-1089-Done.
