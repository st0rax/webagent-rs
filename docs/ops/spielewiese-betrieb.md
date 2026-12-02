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
- Produktiv-EXE (02.12.2026, nach T-1026 Slice 3): Build aus `2b24638`,
  `webagent 0.11.10 (2b2463899)`, SHA-256
  `47BEA1F69F88004FFE6ABA0D55164FC797AA29594217B9C4BB422C87F46EEC59`.
  Backup der vorherigen EXE (`d6b3e5b` / `91BEE16B…`):
  `backups\deploy-20261202-011229\`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets zum Tag nachziehen: `publish-github-release.cmd` im Betriebsordner
  (EXE + `WebView2Loader.dll`); T-1024..T-1026-Deploys kamen lokal aus dem
  Repo, nicht aus dem Release-Asset.
- Policy (Owner 2026-12-02): nach sinnvollen Merges auf `master` Spielewiese
  künftig automatisch mitdeployen.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).