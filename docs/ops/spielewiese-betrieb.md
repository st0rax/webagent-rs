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

## Release `v0.11.12` (Windows GNU)

- Tag zeigt auf Build-Commit `2c0e843`, Doku-Head `8b50f63`.
- Produktiv-SHA (01.12.2026):
  `031F9CF0DF74EF2ED8B5973764E1CB5E90F07A8EEE6AA516C36E5BC76C64F393`.
- Assets nachziehen: `publish-github-release.cmd` im Betriebsordner (EXE +
  `WebView2Loader.dll`).

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).