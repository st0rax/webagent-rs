## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Release live:** [v0.12.20](https://github.com/st0rax/webagent-rs/releases/tag/v0.12.20)
  Assets: `webagent-windows-x86_64.exe` + `.sha256` (93 B). Pool ohne
  Vollscan, E-Mail-Fill, Status ×4 parallel, venice, stabile `account-N`.
- **Branch / PR:** `fix/update-mz-sha` →
  [#220](https://github.com/st0rax/webagent-rs/pull/220) → **0.12.21**
  - Update: MZ-Check (`.sha256` nie als EXE), klarere Fehler
  - UI: keine eingeklappte Mail-Einzeile (`account-1: … · account-2: …`)
  - Clippy: `sort_by_key` / `inspect_err`
- **Policy:** kein Spielewiese-Deploy. 0.12.20 kann per **[Update]**
  0.12.21 holen, sobald getaggt.
- **Naechste Aktion:** CI #220 grün → Merge → Tag `v0.12.21` + GitHub-Assets.

## 2026-12-12 - Update-MZ + UI (0.12.21) — IN PR #220

v0.12.20 bereits published (Merge #219). Follow-up #220 in derselben
Docs-Welle dokumentiert; Ship erst mit Tag/Asset `v0.12.21`.
