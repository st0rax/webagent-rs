**Referenz.** Belegscheibe T-1024; Stand in `docs/CURRENT_WORK.md`.

# T-1024 — Terminal-Chat Slice 1 (+ Continuity-Korrektur)

**Status:** claimed (Branch `feature/T-1024-terminal-chat-ui`, 2026-12-01)
**Issue:** GitHub #116 / PR #122

## Umsetzung

- `webagent chat` (--brain, --headless, --dry-run)
- Modul `src/chat_tui.rs`
- Design: `docs/design/terminal-chat-ui.md`

## Continuity-Invariante (Korrektur am Slice-1-Pfad)

Ursprünglicher Slice-1-Stand rief pro Enter `repl::isolated_query` auf
(`start → new_chat → send → stop`). Die UI-Historie blieb, die
**Provider-Konversation** nicht — jeder Prompt öffnete einen neuen Chat.

Korrektur: sessionfester `PersistentQueryPool`:

| Zustand | API | Provider-`new_chat` |
|---|---|---|
| Erster Turn / nach Ctrl+N | `query_fresh` | ja |
| Folge-Turn nach Erfolg | `query_continue` | nein |

Unit-Belege: `continuity_*` in `src/chat_tui.rs` (kein Live-Brain nötig).
Pool-Spiegel: `repl::pool::test_should_trigger_new_chat_routing`.

## Checks

```bash
cargo test --lib chat_tui
cargo test --lib test_should_trigger_new_chat_routing
cargo fmt --all -- --check
cargo check --features tui
cargo check --no-default-features
```

## Manuell (optional, Live-Brain)

1. `webagent chat --brain <id>`
2. Prompt A: Merke Codewort X.
3. Prompt B: Wie lautet das Codewort? → muss X kennen (gleiche Browser-Konversation).
4. Ctrl+N, dann Prompt C ohne Bezug → neuer Chat, kein X.
