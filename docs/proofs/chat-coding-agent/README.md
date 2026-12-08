# Proof: Pi-artiger Coding-Agent in `webagent chat`

> **Referenz.** WIP-Beleg aus der Grok-Session 2026-12-07/08; nach PR #173 und
> Release v0.12.3 in `master` uebernommen (siehe
> `docs/proofs/release-v0.12.3-2026-12-08/`).

**Datum:** 2026-12-07  
**Branch:** `feature/chat-coding-agent`

## Umfang

- `webagent_core::tool_runner::ManagedToolRunner` — read/bash/edit/write lokal
- `webagent_api::browser_inference::{frame_prompt_with_tools, parse_tool_response}` exportiert
- `webagent_tui::chat_agent` — Tool-Loop über `PersistentQueryPool`
- CLI: Default Tools an; `--no-tools` für Q&A
- Launcher-Default unverändert („Agent starten“ → `webagent chat`)

## Gates (lokal)

```
cargo test -p webagent-core --locked tool_runner::
  → 5 passed

cargo test -p webagent-tui --locked --features tui,webview,test-support chat_agent::
  → 5 passed

cargo test -p webagent-tui --locked --features tui,webview,test-support chat_tui::
  → 20 passed

cargo check -p webagent --locked --features tui,webview --bin webagent
  → ok
```

Kein Live-Brain-Turn in diesem Beleg (kein Login in der Automationssitzung).

## Spielewiese-Deploy

- `deploy-release.ps1 -SkipVerify` → `DEPLOY_OK`
- SHA-256: `EC69EFFAB8FF39749A93B8EC6D560685F7B518F8AD837DC90975EEC33CE28D58`
- Backup: `Desktop\spielewiese\backups\deploy-20261207-044205\`
- Version-Text: `webagent 0.12.0 (68e6852a1+dirty)`
