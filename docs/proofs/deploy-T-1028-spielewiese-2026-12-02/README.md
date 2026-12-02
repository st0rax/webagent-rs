**Referenz.** Deploy-Beleg Spielewiese nach T-1028; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1028 / master `1ee128c` (2026-12-02)

Kein neuer Semver-Tag, kein GitHub-Release. Nur lokaler Produktiv-Tausch
unter `Desktop\spielewiese` inkl. Bridge-Restart, Doctor und `test-bridge`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `1ee128c5c`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.11.10 (1ee128c5c)`
- SHA-256:
  `D087AD85D2E4CBCC94621F25EA96EAD1960D191DB8CB4CD830C55E79373956F0`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1`
- Backup der alten EXE (`6D3A8960…` / T-1027):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-020933\`
- Bridge: `api serve --brain auto --headless --timeout-secs 180`, PID `15776`
- `state.json`: `upstream_master=1ee128c`, `updated=2026-12-02`

## Verifikation

- Doctor: `PASS: Setup konsistent.`
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
