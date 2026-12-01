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
  T-1024/T-1025).
- Produktiv-EXE (02.12.2026, nach T-1025 Slice 2): Build aus `d6b3e5b`,
  `webagent 0.11.10 (d6b3e5bef)`, SHA-256
  `91BEE16B645F75401EFD2DF56816E140E9C565BF828A205ED2128576ADD5130A`.
  Backup der vorherigen EXE (`8ed3aeb` / `24264F94…`):
  `backups\deploy-20261202-002133\`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets zum Tag nachziehen: `publish-github-release.cmd` im Betriebsordner
  (EXE + `WebView2Loader.dll`); T-1024/T-1025-Deploys kamen lokal aus dem
  Repo, nicht aus dem Release-Asset.
- Policy (Owner 2026-12-02): nach sinnvollen Merges auf `master` Spielewiese
  künftig automatisch mitdeployen.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).