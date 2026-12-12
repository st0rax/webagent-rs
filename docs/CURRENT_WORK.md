## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/venice-login-edge-spam` → **0.12.22**
- **Fix:** Venice-Login öffnete endlos Google-Support in Edge — Ursache
  `--force`/`hold_window_open` rief alle 500 ms `account_label()` (Async
  klickt Profil/SSO). Jetzt nur Sync-DOM; venice-Selektoren enger
  (kein breites `Google`/`sign-in`-Href).
- **Release:** [v0.12.20](https://github.com/st0rax/webagent-rs/releases/tag/v0.12.20)
  live; `v0.12.21` ggf. schon getaggt — dieser Fix als **0.12.22**.
- **Policy:** kein Spielewiese-Deploy.
- **Naechste Aktion:** PR → Tag `v0.12.22` + GitHub-Assets.

## 2026-12-12 - Venice Login Edge-Spam (0.12.22) — IN PROGRESS
