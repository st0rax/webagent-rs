**Referenz:** T-1104 — Taskboard-Invariante: legacy done/master-Branch erlauben (T-1060).

**Status:** `in_progress`; PR #264 open, nicht gemerged; `done` erst nach Merge.

**Commit:** `PENDING_T1104_COMMIT` (T-1104-Commit; PR #264 open).

**Fund:** Nach T-1103 (`feat`) schlägt `taskboard_invarianten_halten` jetzt an T-1060 fehl: T-1060 ist `done` mit Branch `master` (direkt auf master abgeschlossen, kein Feature-Branch). Der Check verlangt für alle claimed/done mit claimed_at ab CUTOFF einen Prefix; `master` hat keinen.

**Änderung:** Für `status == "done" && branch == "master"` den Prefix-Check überspringen (historischer Master-Abschluss). Neue Claims mit `master` bleiben verboten, weil sie nicht `done` sind. Keine Änderung an T-1060 oder seinem Branch.

**Verifikation:** PR-#264-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1103 done.

**Nächste Aktion:** PR #264 reviewen/mergen; danach T-1089/PR #262 Re-Run und T-1089-Done.
