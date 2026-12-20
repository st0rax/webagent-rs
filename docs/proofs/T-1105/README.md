**Referenz:** T-1105 — Taskboard-Invariante: Prefix/ID nur für active Claims, nicht für historical done.

**Status:** `in_progress`; PR #265 open, nicht gemerged; `done` erst nach Merge.

**Commit:** `fe1497a3840feab885985abebfcf1103a4764894` (T-1105-Commit; PR #265 open).

**Fund:** Nach T-1103/T-1104 schlägt `taskboard_invarianten_halten` jetzt an T-1061 fehl: T-1061 ist `done` mit Branch `feat/launcher-agent-mesh-tools`; der Check verlangt nach dem Prefix eine Task-ID (`T-...`), die der historische Branch nicht enthält. Der Prinzipienfehler ist, den Branch-Prefix/ID-Check auch für `done` anzuwenden. Historical done-Tracks dürfen direkt auf master oder ohne Task-ID im Branch liegen.

**Änderung:** Den Prefix/ID-Check auf `status == "claimed"` begrenzen. Done-Tasks bleiben bei `done_at`/owner-Prüfung; neue Claims mit ungültigem Branch weiterhin fail-closed. T-1103/T-1104 bleiben kompatibel, sind aber für den systemicen Fall nicht mehr nötig.

**Verifikation:** PR-#265-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1104 done.

**Nächste Aktion:** PR #265 reviewen/mergen; danach T-1089/PR #262 Re-Run und T-1089-Done.
