**Referenz.** Belegscheibe T-1026; Stand in `docs/CURRENT_WORK.md`.

# T-1026 — Terminal-Chat Slice 3 (Tool-Status-Leiste)

**Status:** claimed → PR (Branch `feature/T-1026-terminal-chat-slice-3`)
**Issue:** GitHub #116 / Folge von T-1025
**Branch:** `feature/T-1026-terminal-chat-slice-3`

## Umsetzung

- `ChatApp.tools` / `ToolPhase` / `upsert_tool` / `format_tool_status_line`
- Layout-Zeile zwischen Transcript und Input; Tab für Detail
- Soft-Cancel setzt inflight Tools auf `cancel`
- Dry-Run emittiert simulierte `bash`/`read`-Phasen
- Continuity + Streaming + ESC unverändert (Fresh nur Erstturn/Ctrl+N)

## Grenze

Live-Brain-Chat ohne Agent-Tool-Loop: Leiste idle (`tools: —`).
AgentController/API-Bridge-Anbindung = deferred optional.

## Checks (lokal, 2026-12-02)

```text
cargo test --lib chat_tui                 → 20 passed
cargo fmt --all -- --check                → 0
cargo check --features tui                → 0
cargo check --no-default-features         → 0
cargo clippy --locked --no-default-features --all-targets -- -D warnings → 0
```
