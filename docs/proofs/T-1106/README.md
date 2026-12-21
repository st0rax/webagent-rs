**Referenz:** T-1106 — Taskboard-Invariante: in_progress-Status unterstützen (T-1062).

**Status:** `done` auf `master` via PR #266 (Merge-Commit `7dd27ef`); PR #262 schließt nur den T-1106-Status.

**Commit:** `e65b349` (T-1106-Commit); PR #266 merged as `7dd27ef`; PR #262 closes T-1106.

**Fund:** Die Status-Match-Armen der Invariante kennen nur `free`, `deferred`, `claimed` und `done`. T-1062 ist legitim `in_progress` (owner grok-agent, branch master, claimed_at 2026-12-12) und löst „unbekannter Status 'in_progress'“ aus. Der Status ist kein Invalidwert; er ist ein aktiver, nicht abgeschlossener Task.

**Änderung:** `"in_progress"` zum Match-Arma addieren. Die Feature-Branch-Konvention bleibt über T-1105 nur für `claimed` aktiv; `in_progress` wird nicht daran gemessen. T-1062 behält owner/branch/claimed_at; keine Änderung an seinem Inhalt.

**Verifikation:** PR-#266-CI (Linux/Windows Full Features) für `taskboard_invarianten_halten`; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain.

**Grenzen:** Test-/Board-Invariante only; kein Feature-/Release-/Deploy; T-1089 bleibt in_progress; T-1105 done.

**Abschluss:** PR #266 merged as `7dd27ef`; PR #262 schließt T-1106 `done`. Nächste Aktion: PR #262 Re-Run (T-1089) und danach T-1089-Done.
