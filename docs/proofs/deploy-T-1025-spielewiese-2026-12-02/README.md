**Referenz.** Deploy-Beleg Spielewiese nach T-1025 Slice 2; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1025 / master `d6b3e5b` (2026-12-02)

Kein neuer Semver-Tag, kein GitHub-Release. Nur lokaler Produktiv-Tausch
unter `Desktop\spielewiese` inkl. Bridge-Restart, Doctor und `test-bridge`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `d6b3e5bef`
- Toolchain: `stable-x86_64-pc-windows-gnu` (Directory-Override) + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.11.10 (d6b3e5bef)`
- SHA-256:
  `91BEE16B645F75401EFD2DF56816E140E9C565BF828A205ED2128576ADD5130A`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` (Wartungsflag, Bridge-Stopp, Backup, EXE-Tausch,
  `state.json`, Bridge-Start, Doctor, `test-bridge`)
- Backup der alten EXE (`24264F9420AA…B6CB04` / `8ed3aeb01`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-002133\`
- Neuer Bridge-Prozess: `api serve --brain auto --headless --timeout-secs 180`,
  PID `9160`, nur Loopback `127.0.0.1:8788`
- Nachzug: `state.json` `upstream_master=d6b3e5b`, `updated=2026-12-02`
  (Deploy-Skript schreibt nur SHA/Version)

## Verifikation

- Doctor: `PASS: Setup konsistent.` (OpenCode im PATH: WinGet-Paket
  `Anomaly.OpenCode`)
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
- Keine Tokens gelesen/ausgegeben; DeepSeek unverändert manuell; kein Tag.
