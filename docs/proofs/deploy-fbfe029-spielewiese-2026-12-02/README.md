**Referenz.** Deploy-Beleg Spielewiese (frische EXE auf Nutzerwunsch);
Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — master `fbfe029` (2026-12-02)

Kein neuer Semver-Tag, kein GitHub-Release. Frischer Rebuild + lokaler
Produktiv-Tausch unter `Desktop\spielewiese` inkl. Bridge-Restart, Doctor
und `test-bridge`. Master lag bereits bei `fbfe029` (Docs nach T-1029 /
`487a56a`); Nutzer wollte trotzdem neue EXE.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `fbfe029d2`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.12.0 (fbfe029d2)`
- SHA-256:
  `6604222197585DF8D66565BDD24B6AA0FA2465FD20C8ACDF9E5A575BEB3F3CBE`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` — sauberer Lauf (Doctor + test-bridge grün
  im Skript).
- Nachlauf: `state.json` `upstream_master` auf `fbfe029` gesetzt (Skript
  aktualisiert nur SHA/Version).
- Bridge: `api serve --brain auto --headless --timeout-secs 180`, PID
  `25604`.
- Backup der alten EXE (`4DD42997…` / `487a56ae0`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-070702\`

## Verifikation

- Doctor: `PASS: Setup konsistent.`
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
