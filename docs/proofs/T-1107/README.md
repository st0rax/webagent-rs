**Referenz:** T-1107 — Board-Data-Hygiene: done_at für T-1063..T-1065 (T-1090-Rekoniliation).

**Status:** `in_progress`; PR #267 open, nicht gemerged; `done` erst nach Merge.

**Commit:** `5ac63c25123203dd8d232118ed095cdd4bc438ce` (T-1107-Commit; PR #267 open).

**Fund:** `taskboard_invarianten_halten` verlangt für `done`-Tasks ein `done_at`. T-1063/T-1064/T-1065 sind via T-1090-Rekoniliation (PR #256, Merge `e21488e`) als done im Board, haben aber kein `done_at`; der Test panicte zunächst an T-1063: „'done' ohne done_at“. Die Proof-Pfade dieser Tasks sind historisch/legacy (T-1063 proof = Silent Test, nicht der G-003-Onboarding-Task); die Board-Rekoniliation ist die maßgebliche Quelle für den Status.

**Änderung:** `done_at = 2026-12-19T10:05:00+01:00` und `done_at_source = "T-1090 reconciliation (PR #256 / merge e21488e)"` für T-1063/T-1064/T-1065 setzen. T-1106 als done markieren. Keine Änderung an T-1063..T-1065-Inhalten/Proofs.

**Verifikation:** PR-#267-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Board-Data-Hygiene only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1106 done.

**Nächste Aktion:** PR #267 reviewen/mergen; danach T-1089/PR #262 Re-Run und T-1089-Done.
