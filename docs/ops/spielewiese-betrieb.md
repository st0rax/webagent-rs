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
- Produktiv-EXE (06.12.2026, nach Phase 21): Build aus master `68e6852`,
  `webagent 0.12.0 (68e6852a1)`, SHA-256
  `66BAD9DD5D97F4FB1F2FD172BA2E8595C86E20C31BF5B34714F7316AFBF8F78B`.
  Backup der vorherigen EXE (`c9e64ae39` / `2FA1315F…`):
  `backups\deploy-20261206-165615\`. Beleg:
  `docs/proofs/deploy-phase21-spielewiese-2026-12-06/`.
- Features des Produktiv-Builds: `tui,webview` (GNU).
- Assets: Release-Workflow an Tag `v*` (EXE + `WebView2Loader.dll`).
  GitHub-Release-Asset ist Produktwahrheit; Spielewiese-Deploy nur daraus
  (oder byte-identischer SHA). Siehe `docs/ops/docs-steward.md`.
- Policy (Owner 2026-12-02, verschaerft 2026-12-12): nach sinnvollen Merges
  auf `master` zuerst Tag/GitHub-Release, dann Spielewiese mitdeployen.
  Deploy ohne GitHub-Publish = nicht erledigt.
- Rollback: Backup-Ordner oben nach `Desktop\spielewiese` zurueckspielen
  bzw. `deploy-release.ps1` mit der gesicherten EXE.

## OpenCode-Transkripte

SQLite: `%USERPROFILE%\.local\share\opencode\opencode.db`
(`session_v2`, `session_message`, `session_part`).