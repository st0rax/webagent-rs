**Referenz.** Deploy-Beleg Spielewiese nach T-1026 Slice 3; Stand in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — T-1026 / master `2b24638` (2026-12-02)

- **Build:** `cargo build --locked --release --no-default-features --features tui,webview`
- **Version:** `webagent 0.11.10 (2b2463899)`
- **SHA-256:** `47BEA1F69F88004FFE6ABA0D55164FC797AA29594217B9C4BB422C87F46EEC59`
- **Loader:** unverändert `465A7DDF…0A6F`
- **Backup:** `backups\deploy-20261202-011229\` (alt `91BEE16B…` / `d6b3e5b`)
- **Bridge:** neu PID `1192` auf `127.0.0.1:8788`
- **Abnahme:** Doctor `PASS: Setup konsistent.`; `test-bridge`
  `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop)
- **Semver:** kein neuer Tag; Cargo bleibt `0.11.10`, GitHub-Tag `v0.11.12`
  bleibt Release-Historie (bewusst).
