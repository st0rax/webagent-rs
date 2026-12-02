**Referenz.** Deploy-Beleg Spielewiese nach T-1029; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1029 / master `487a56a` (2026-12-02)

Kein neuer Semver-Tag, kein GitHub-Release. Nur lokaler Produktiv-Tausch
unter `Desktop\spielewiese` inkl. Bridge-Restart, Doctor und `test-bridge`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `487a56ae0`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.12.0 (487a56ae0)`
- SHA-256:
  `4DD429978D7252F57B651CFC32ECF26F9B493E98324F7ED11C89703AA7080A06`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` (erster Lauf: Doctor 1 FAIL während Wartung —
  sehr wahrscheinlich Watchdog-„kürzlich gelaufen“-Fenster; Rollback setzte
  `state.json` zurück, EXE blieb wegen Dateisperre die neue).
- Manuelle Korrektur analog T-1024: `state.json` auf neue SHA/Version und
  `upstream_master=487a56a` gesetzt; Bridge PID `4540` unverändert
  (`api serve --brain auto --headless --timeout-secs 180`).
- Backup der alten EXE (`402C2DE9…` / v0.12.0 Finish):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-063500\`

## Verifikation

- Doctor: `PASS: Setup konsistent.`
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
