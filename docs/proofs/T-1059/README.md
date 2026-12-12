> **Referenz** — Beleg für T-1059 (Launcher Grok-Bot Messenger default).

# T-1059 — Launcher Grok-Bot Messenger

## DoD

- Default-View = Instant-Messenger-Stil: Sidebar Agenten, Hauptfläche Detail/Maske
- `[Neuer Agent]`: Name, Aufgabe, Brain-Dropdown (default `auto`)
- Alte Pool/Login/Update/Evolve-UI hinter `[Settings]`
- Persistenz: `data/agents/<name>.json` via `GET/POST/DELETE /api/agents`
- Docs-Steward: CURRENT_WORK + TASKBOARD in derselben Welle; Version **0.12.25**
- Kein Spielewiese-only-Ship — nach Merge Tag `v0.12.25` + GitHub-Release-Asset

## Verifikation

```
cargo test -p webagent-webui --lib launcher_html_is_embedded
cargo test -p webagent-webui --lib sanitize_agent_filename_keeps_safe_chars
cargo test -p webagent-webui --lib agents_api_persists_name_task_brain_auto
```

PR: https://github.com/st0rax/webagent-rs/pull/228 (merged `637d881`)  
Tag: `v0.12.25`

Release: https://github.com/st0rax/webagent-rs/releases/tag/v0.12.25

