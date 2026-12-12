> **Referenz** — Follow-up-Beleg für T-1059 Messenger-Relay (PR #231).

# T-1059 Follow-up — Grok-Bot Messenger Relay (PR #231)

## Scope

Functional Instant Messenger (not UI-only):

- Chat pane + compose in main area; agent form docked below
- `POST /api/agents/message` → `webagent_api::relay::relay_single_turn`
- `GET /api/agents/transcript?agent=<name>` — persisted `data/agents/<name>.chat.jsonl`
- `brain=auto` → first logged-in pool brain (sorted brain ids)
- Settings view unchanged: Pool/Login/Update (`view-settings`)

## Verification (automated)

```bash
cargo test -p webagent-webui --lib launcher_html_is_embedded
cargo test -p webagent-webui --lib agent_message_turn_validates_before_relay
cargo test -p webagent-webui --lib agent_transcript_roundtrip
cargo test -p webagent-webui --lib build_agent_prompt_includes_task_when_set
cargo test -p webagent-webui --lib agents_api_persists_name_task_brain_auto
cargo test -p webagent-webui --lib launcher_post_agents_message_http_rejects_unknown_agent
cargo test -p webagent-webui --lib launcher_get_agents_transcript_http
```

## CI

PR https://github.com/st0rax/webagent-rs/pull/231 — all checks green (HEAD siehe `docs/CURRENT_WORK.json`).

## Release

- Merge #231 → `0973f79` on `master`; tag **v0.12.26**; workflow `48948536954` success.
- Windows asset: `webagent-windows-x86_64.exe` (SHA-256 `29a01899…d5323` per GitHub Release digest).

## Live smoke (manual)

Requires **v0.12.26** EXE (not 0.12.25 / `637d881` without `/api/agents/message`).

1. `webagent launcher` → Agenten → `+` or select agent
2. Send message in chat → expect assistant reply text (not “chat window started”)
3. Re-select agent → transcript reloads from `*.chat.jsonl`

Eingeloggter Brain (oder `brain=auto` mit mindestens einem grünen Pool-Slot) nötig.