**Referenz:** T-1107 — Board-Data-Hygiene: done_at für T-1063..T-1065 (T-1090-Rekoniliation).

**Status:** `done` auf `master` via PR #267 (Merge-Commit `4618d5c`); PR #262 schließt nur den T-1107-Status.

**Commit:** `43241b3` (T-1107-Commit); PR #267 merged as `4618d5c`; PR #262 closes T-1107. T-1089-Kandidat-Commit: `952b2b87b1a4ebf7e3cef2e3eb38344eb18aba7d` (Mirror-Rekonstruktion).

**Fund:** `taskboard_invarianten_halten` verlangt für `done`-Tasks ein `done_at`. T-1063/T-1064/T-1065 sind via T-1090-Rekoniliation (PR #256, Merge `e21488e`) als done im Board, haben aber kein `done_at`; der Test panicte zunächst an T-1063: „'done' ohne done_at“. Die Proof-Pfade dieser Tasks sind historisch/legacy (T-1063 proof = Silent Test, nicht der G-003-Onboarding-Task); die Board-Rekoniliation ist die maßgebliche Quelle für den Status.

**Änderung:** `done_at = 2026-12-19T10:05:00+01:00` und `done_at_source = "T-1090 reconciliation (PR #256 / merge e21488e)"` für T-1063/T-1064/T-1065 setzen. T-1106 als done markieren. Keine Änderung an T-1063..T-1065-Inhalten/Proofs.

**Verifikation:** PR-#267-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Board-Data-Hygiene only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1106 done.

**Abschluss:** PR #267 merged as `4618d5c`; PR #262 schließt T-1107 `done`. Die `TASKBOARD.md`-Mirrorzeilen wurden im T-1089-Kandidaten auf reine Statuswerte reduziert (JSON/MD-Synchronität; Detailtabelle außerhalb des Mirrors bleibt). Die `done_at`-Feldwerte wurden zusätzlich in den T-1089-Kandidaten übernommen (Commit `a6d9dac60906426a7fd8981b122f6338df395c8c`), damit PR #262 die Invariante besteht. Nächste Aktion: PR #262 Re-Run (T-1089) und danach T-1089-Done.
