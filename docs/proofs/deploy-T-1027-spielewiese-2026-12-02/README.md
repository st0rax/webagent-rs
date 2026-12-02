**Referenz.** Deploy-Beleg Spielewiese nach T-1027; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1027 / master `9ca6b51` (2026-12-02)

- **Build:** `cargo build --locked --release --no-default-features --features tui,webview`
- **Version:** `webagent 0.11.10 (9ca6b5170)`
- **SHA-256:** `6D3A896012AA262766DB206980CC7B728CF7B20CD66B3E56EB22EE351888ADB3`
- **Loader:** unverändert `465A7DDF…0A6F`
- **Backup:** `backups\deploy-20261202-014755\` (alt `47BEA1F69F88` / T-1026)
- **Bridge:** neu PID `21636` auf `127.0.0.1:8788` via `ensure-bridge.ps1`
  (`api serve --brain auto --headless --timeout-secs 180`)
- **Abnahme:** Doctor `PASS: Setup konsistent.`; `test-bridge`
  `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
- **Semver:** kein neuer Tag; Cargo bleibt `0.11.10`
