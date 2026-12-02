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

## Release `v0.11.12` (Windows GNU) und Folge-Deploy

- Tag `v0.11.12` zeigt weiter auf Build-Commit `2c0e843` (kein neuer Tag fuer
  T-1024/T-1025/T-1026). Cargo bleibt `0.11.10`; Deploy-Builds tragen
  Commit-SHA — bewusster Semver-Drift, kein Bug.
- Produktiv-EXE (02.12.2026, nach T-1028): Build aus `1ee128c`,
  `webagent 0.11.10 (1ee128c5c)`, SHA-256
  `D087AD85D2E4CBCC94621F25EA96EAD1960D191DB8CB4CD830C55E79373956F0`.
  Backup der vorherigen EXE (T-1027 / `6D3A8960…`):
  `backups\deploy-20261202-020933\`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets zum Tag nachziehen: `publish-github-release.cmd` im Betriebsordner
  (EXE + `WebView2Loader.dll`); Folge-Deploys kamen lokal aus dem Repo,
  nicht aus dem Release-Asset.
- Policy (Owner 2026-12-02): nach sinnvollen Merges auf `master` Spielewiese
  künftig automatisch mitdeployen.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).