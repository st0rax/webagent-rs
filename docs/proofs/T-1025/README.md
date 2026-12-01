**Referenz.** Belegscheibe T-1025; Stand in `docs/CURRENT_WORK.md`.

# T-1025 — Terminal-Chat Slice 2 (Streaming + ESC-Cancel)

**Status:** done (PR #123 gemergt als `0f300ab`, 2026-12-01)
**Issue:** GitHub #116 / Folge von T-1024
**Branch:** `feature/T-1025-terminal-chat-slice-2` (Heads `b262d42`, `fd831a8`)

## Umsetzung

- `PersistentQueryPool::query_fresh_streaming` / `query_continue_streaming`
  mit Partial-Channel und `AtomicBool`-Cancel (Soft-Abort, kein Browser-Stop).
- `chat_tui`: Live-Partials im Viewport; ESC/Ctrl+C bricht laufenden Turn ab;
  Idle-ESC beendet weiter die App.
- Dry-Run: wachsende Echo-Chunks + Cancel.
- Continuity unverändert: Fresh nur Erstturn/Ctrl+N.

## Checks

```bash
cargo test --lib chat_tui
cargo test --lib cancel_flag_is_soft_abort_marker
cargo test --lib test_should_trigger_new_chat_routing
cargo fmt --all -- --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo check --features tui
cargo check --no-default-features
```

CI auf `fd831a8`: alle fünf Checks success; Merge `0f300ab`.
