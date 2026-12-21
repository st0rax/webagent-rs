**Referenz:** T-1095 — Repository-Ordnung: CURRENT_WORK UTF-16/NUL-Rest entfernen und gemergte Doku-Worktrees/Branches aufräumen.

**Status:** `done` auf `master` via PR #259 (Merge-Commit `b3c4b1d`); PR #260 schließt nur den Board/CURRENT_WORK-Status.

**Commit:** `46045bcf739ab009163c35c61542bffcb5cbc8de` (T-1095-Commit); PR #259 merged as `b3c4b1d`; PR #260 closes T-1095.

**Scope:** `docs/CURRENT_WORK.md`, `docs/CURRENT_WORK.json`, `docs/TASKBOARD.json`, `docs/TASKBOARD.md`, dieses Beleg. Keine Feature-/Release-/Deploy-Änderungen.

**Vorher:**
- `docs/CURRENT_WORK.md`: 93.586 Bytes, 246 lines, 156 NUL-Bytes, valid UTF-8, aber Lines 238-246 sind ein UTF-16LE-/Mojibake-Rest (`## Publish-Fakten (D-2 Ship-Falle, 2026-12-19)`, `- **Merge-Commit:** `3f0ff727` ...`, `- **Tree-Gleichheit:** ...`) nach dem letzten sauberen Line 237.
- `docs/CURRENT_WORK.json`: 143.145 Bytes, 0 NULs, valid JSON; die JSON ist die Quelle, die `.md`-Garbage ist ein Mirror-Artefakt.
- Gemergte lokale Worktrees/Branches: `chore/T-1090-repo-order`, `docs/T-1091-sdlc-dogfooding-guide`, `docs/T-1092-master-docs`, `docs/T-1093-close-docs-tasks`, `docs/T-1094-closure-record`; ihre Remote-Branches waren nach Merge gone, die Worktrees waren clean.
- Nicht angefasst: T-1089-WIP `0314fa4` (nicht merged), T-1082 `dee1c0d` (nicht merged), `backup/p500-20261219/*`, alter Clone/worktree `/root/webagent-rs-sdlc` mit untracked JSON.

**Nachher:**
- `docs/CURRENT_WORK.md`: 246 lines (237 saubere Content-Lines + 9-line T-1095-Section), 0 NUL-Bytes, valid UTF-8; der letzte saubere Line 237 bleibt erhalten.
- `docs/CURRENT_WORK.json`: valid JSON, `t1095`-Objekt, aktualisierter `status`/`next_action`/`taskboard`.
- `docs/TASKBOARD.json`/`.md`: T-1095 `done` via PR #259/#260; `merge_commit` `b3c4b1d`.
- Lokal entfernt: die fünf gemergten Doku-Worktrees und lokalen Branches T-1090..T-1094. Neu: `/root/webagent-rs-master` auf `master` (042405a). Behalten: `/root/webagent-rs` (T-1089-WIP), `/root/webagent-rs-t1082` (T-1082-WIP), `/root/webagent-rs-sdlc` (alter Clone), `backup/p500-20261219/*`.
- Startup-Markdown-Simulation: OK (25 living docs, 275 md files); JSON valid; `git diff --check` clean.

**Grenzen:**
- Kein Feature-Code, kein Release/Tag/Deploy.
- Kein Merge des T-1089-WIPs; T-1089 bleibt claimed.
- Keine Löschung von WIPs, Backups oder `/root/webagent-rs-sdlc`.
- T-1062 bleibt `in_progress`.
- Kein cargo-gate (kein `rustc`/`cargo` in `PATH`); CI läuft per PR #259.

**Abschluss:** PR #259 merged as `b3c4b1d`; PR #260 schließt T-1095 `done`. Nächste Aktion: D-2 Runde 2c/Re-Review.
