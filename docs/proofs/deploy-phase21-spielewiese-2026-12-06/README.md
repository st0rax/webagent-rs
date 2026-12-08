**Referenz.** Deploy-Beleg Spielewiese nach Phase 21; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — Phase 21 / master `68e6852` (2026-12-06)

Kein neuer Semver-Tag, kein GitHub-Release. Nach T-1050..T-1052 (UI-Crates)
Release-Build und lokaler Produktiv-Tausch unter `Desktop\spielewiese`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `68e6852a1`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc (WinGet-Paket)
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.12.0 (68e6852a1)`
- SHA-256:
  `66BAD9DD5D97F4FB1F2FD172BA2E8595C86E20C31BF5B34714F7316AFBF8F78B`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` — erster Lauf: EXE + State gesetzt, Bridge neu;
  Doctor FAIL (1 Prüfung) → State-Rollback; EXE-Rollback scheiterte wegen
  Dateisperre (Bridge hielt die neue EXE). Produktiv blieb die neue Binary.
- Nachlauf: `state.json` auf neue SHA/`binary_version`/`upstream_master=68e6852`
  gesetzt; Doctor PASS; `test-bridge` 9/9.
- Bridge: PID `24976` auf `http://127.0.0.1:8788`.
- Backup der alten EXE (`2FA1315F…` / `c9e64ae39`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261206-165615\`

## Aufräumen

- `prune-deploy-backups.ps1 -Keep 3` (9 alte `deploy-*` entfernt)
- Config-Backups: `backup-config.ps1 -Prune -Keep 10`
- Logs: Retention + `watchdog.log` rotiert

## Verifikation

- Doctor: `PASS: Setup konsistent.`
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
