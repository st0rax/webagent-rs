**Referenz.** Deploy-Beleg Spielewiese nach T-1030; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1030 / master `c9e64ae` (2026-12-02)

Kein neuer Semver-Tag, kein GitHub-Release. Merge PR **#128**, Release-Build,
lokaler Produktiv-Tausch unter `Desktop\spielewiese`.

## Build

- Quelle: `C:\Users\lonov\webagent-rs` auf `master` @ `c9e64ae39`
- Toolchain: `stable-x86_64-pc-windows-gnu` + WinLibs gcc (WinGet-Paket)
- Befehl: `cargo build --locked --release --no-default-features --features tui,webview`
- `--version`: `webagent 0.12.0 (c9e64ae39)`
- SHA-256:
  `2FA1315F77ED4103C4978DD636BDDAB975FA9710B9935F46A5FD5918369C3F14`
- `WebView2Loader.dll` unverändert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- Skript: `deploy-release.ps1` — erster Lauf: Doctor FAIL (ohne `opencode` im
  PATH während des Skript-Doctor; State-Rollback, EXE blieb gesperrt die neue).
- Nachlauf: `state.json` manuell auf neue SHA/`binary_version`/`upstream_master=c9e64ae`
  gesetzt; Doctor mit OpenCode im PATH → PASS; `test-bridge` 9/9.
- Bridge: `api serve --brain auto --headless --timeout-secs 180`, PID `25348`.
- Backup der alten EXE (`66042221…` / `fbfe029d2`):
  `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261202-073302\`

## Verifikation

- Doctor: `PASS: Setup konsistent.` (mit OpenCode v2.4.1 im PATH)
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
