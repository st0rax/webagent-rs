**Referenz:** T-1105 — Taskboard-Invariante: Prefix/ID nur für active Claims, nicht für historical done.

**Status:** `done` auf `master` via PR #265 (Merge-Commit `344aad3`); PR #262 schließt nur den T-1105-Status.

**Commit:** `47c6665` (T-1105-Commit); PR #265 merged as `344aad3`; PR #262 closes T-1105.

**Fund:** Nach T-1103/T-1104 schlägt `taskboard_invarianten_halten` jetzt an T-1061 fehl: T-1061 ist `done` mit Branch `feat/launcher-agent-mesh-tools`; der Check verlangt nach dem Prefix eine Task-ID (`T-...`), die der historische Branch nicht enthält. Der Prinzipienfehler ist, den Branch-Prefix/ID-Check auch für `done` anzuwenden. Historical done-Tracks dürfen direkt auf master oder ohne Task-ID im Branch liegen.

**Änderung:** Den Prefix/ID-Check auf `status == "claimed"` begrenzen. Done-Tasks bleiben bei `done_at`/owner-Prüfung; neue Claims mit ungültigem Branch weiterhin fail-closed. T-1103/T-1104 bleiben kompatibel, sind aber für den systemicen Fall nicht mehr nötig.

**Verifikation:** PR-#265-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1104 done.

**Abschluss:** PR #265 merged as `344aad3`; PR #262 schließt T-1105 `done`. Nächste Aktion: PR #262 Re-Run (T-1089) und danach T-1089-Done.
