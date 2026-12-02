**Referenz.** Deploy-Beleg Spielewiese `v0.12.0`; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — `v0.12.0` / `e95de46` (2026-12-02)

Nach T-1028-Deploy auf `1ee128c` (0.11.10) Semver-Bump und Produktiv-Tausch
auf Cargo `0.12.0`, damit GitHub latest und Spielewiese übereinstimmen.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `e95de4670`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.12.0 (e95de4670)`
- SHA-256:
  `402C2DE9BFB6E031EAAEA5FBAE2764AFE52A4CA3ED14C3BF438E41CD530FB6F0`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1`
- Backup der vorherigen EXE (`D087AD85…` / T-1028 @ `1ee128c`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-022048\`
- Bridge: `api serve --brain auto --headless --timeout-secs 180`, PID `19036`
- `state.json`: `upstream_master=e95de46`, `release_tag=v0.12.0`,
  `updated=2026-12-02`

## Verifikation

- Doctor: `PASS: Setup konsistent.` (OpenCode im PATH)
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
