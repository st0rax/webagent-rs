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
  T-1024).
- Produktiv-EXE (01.12.2026 Abend, nach T-1024): Build aus `8ed3aeb`,
  `webagent 0.11.10 (8ed3aeb01)`, SHA-256
  `24264F9420AA56199F9D43B8C34BA5EA428D694056B7509CB6E3F63F87B6CB04`.
  Backup der vorherigen EXE: `backups\deploy-20261201-233712\`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets zum Tag nachziehen: `publish-github-release.cmd` im Betriebsordner
  (EXE + `WebView2Loader.dll`); der T-1024-Deploy kam lokal aus dem Repo,
  nicht aus dem Release-Asset.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).