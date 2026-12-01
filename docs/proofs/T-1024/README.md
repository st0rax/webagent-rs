**Referenz.** Belegscheibe T-1024; Stand in `docs/CURRENT_WORK.md`.

# T-1024 — Terminal-Chat Slice 1

**Status:** claimed (Branch `feature/T-1024-terminal-chat-ui`, 2026-12-01)
**Issue:** GitHub #116

## Umsetzung

- `webagent chat` (--brain, --headless, --dry-run)
- Modul `src/chat_tui.rs`
- Design: `docs/design/terminal-chat-ui.md`

## Checks

```bash
cargo test --lib chat_tui
cargo fmt --all -- --check
cargo check --features tui
cargo check --no-default-features
```