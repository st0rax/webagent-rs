**Referenz.** Deploy-Beleg Spielewiese nach T-1024; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1024 / master `8ed3aeb` (2026-12-01)

Kein neuer Semver-Tag, kein GitHub-Release. Nur lokaler Produktiv-Tausch
unter `Desktop\spielewiese` inkl. Bridge-Restart, Doctor und `test-bridge`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `8ed3aeb01`
- Toolchain: `stable-x86_64-pc-windows-gnu` (Directory-Override) + WinLibs gcc
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.11.10 (8ed3aeb01)`
- SHA-256:
  `24264F9420AA56199F9D43B8C34BA5EA428D694056B7509CB6E3F63F87B6CB04`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` (Wartungsflag, Bridge-Stopp, Backup, EXE-Tausch,
  `state.json`, Bridge-Start)
- Backup der alten EXE (`031F9CF0…C64F393` / `2c0e84389`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261201-233712\`
- Neuer Bridge-Prozess: `api serve --brain auto --headless --timeout-secs 180`,
  PID `16832`, nur Loopback `127.0.0.1:8788`

## Zwischenfall und Nachzug

- Erster Doctor-Lauf im Deploy-Shell scheiterte an fehlendem `opencode` im
  PATH (1 FAIL: „Alle 10 webagent-Modelle registriert“). Rollback setzte
  `state.json` zurück, konnte die EXE aber nicht überschreiben (Datei in
  Benutzung durch die neue Bridge).
- Danach: `state.json` auf neue SHA/Version und `upstream_master=8ed3aeb`
  nachgezogen; Doctor mit OpenCode im PATH erneut grün; `test-bridge` 9/9
  grün (inkl. OpenCode-Tool-Loop).

## Verifikation

- Doctor: `PASS: Setup konsistent.`
- `test-bridge`: `PASS: Bridge vollstaendig gruen.`
- Keine Tokens gelesen/ausgegeben; DeepSeek unverändert manuell.
