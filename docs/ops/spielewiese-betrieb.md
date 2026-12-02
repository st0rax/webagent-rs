**Referenz.** Betriebshinweis zu Spielewiese/Sync; laufender Stand in `docs/CURRENT_WORK.md`.

# Spielewiese (Windows-Betrieb) – Sync mit diesem Repo

Der Produktivordner `Desktop\spielewiese` ist **nicht** Teil von `webagent-rs`.
Dort liegen OpenCode-Config, Bridge-Skripte, Patch-Exporte und die
Produktiv-`webagent.exe`.

## Origin aktuell halten

- Kanonischer Klon: `%LOCALAPPDATA%\Temp\opencode\webagent-rs-review` auf
  `origin/master`.
- Im Betriebsordner: `sync-origin.cmd` (ruft `sync-origin.ps1` auf).
- PowerShell 5.1: Befehle mit `;` ketten, nicht `&&`.

## Release `v0.12.0` (Windows GNU) — aktuelle Spielewiese

- Tag/Cargo: `v0.12.0` / `0.12.0` (Semver-Tag-Commit `e95de46`). Frueherer
  Drift Cargo `0.11.10` vs Tag `v0.11.12` ist beendet.
- Produktiv-EXE (02.12.2026, frischer Rebuild): Build aus master
  `fbfe029`, `webagent 0.12.0 (fbfe029d2)`, SHA-256
  `6604222197585DF8D66565BDD24B6AA0FA2465FD20C8ACDF9E5A575BEB3F3CBE`.
  Backup der vorherigen EXE (`487a56ae0` / `4DD42997…`):
  `backups\deploy-20261202-070702\`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets: Release-Workflow an Tag `v*` plus lokal
  `publish-github-release.ps1` (EXE + `WebView2Loader.dll`).
- Policy (Owner 2026-12-02): nach sinnvollen Merges auf `master` Spielewiese
  künftig automatisch mitdeployen.
- Rollback: Backup-Ordner oben nach `Desktop\spielewiese` zurueckspielen
  bzw. `deploy-release.ps1` mit der gesicherten EXE.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).