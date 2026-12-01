**Referenz.** Design zu GitHub Issue #116 und Task T-1024; Stand in `docs/CURRENT_WORK.md`.

# Terminal-Chat-UI (OpenCode/Pi-Anlehnung)

## Ziel

Vollbild-Terminal-Chat getrennt von `webagent tui` (Pool/Wand/Bench) und
`webagent repl` (zeilenorientiert). Default bleibt die Web-UI.

## Befehl

`webagent chat [--brain auto] [--headless] [--dry-run]`

- Erfordert Build mit `--features tui` (ratatui/crossterm).
- `--dry-run`: keine Browser-Session; Antwort ist Echo (Tests/Demo).

## Laufzeit / Konversations-Kontinuität

Turns laufen über einen **sessionfesten** `repl::PersistentQueryPool`:

- Erster erfolgreicher Turn bzw. nach **Ctrl+N**: `query_fresh` → Provider-`new_chat`.
- Weitere Turns in derselben Session: `query_continue` → **kein** `new_chat`.
- Browser/Profil bleiben zwischen Turns stehen (Worker-Thread pro Brain).

**Nicht** `repl::isolated_query`: die ist für Swarm/Self-Research gedacht und
startet bewusst jedes Mal `start → new_chat → send → stop`. UI-only-Historie
ohne Provider-Fortsetzung wäre eine Scheinkontinuität.

Timeouts und Circuit-Breaker bleiben dieselben wie im Pool-Pfad. Kein zweiter
Session-Store.

## UI-Layout

```
┌─ brain · status ─────────────────────────────┐
│ Transcript (scrollbar)                        │
│                                               │
├─ input (multiline) ──────────────────────────┤
│ footer: shortcuts                             │
└───────────────────────────────────────────────┘
```

- **Enter:** senden (wenn nicht `Shift`)
- **Shift+Enter:** Zeilenumbruch
- **Ctrl+N:** neue Provider-Konversation (nächster Turn = Fresh)
- **Esc:** beenden (kein harter Abbruch eines laufenden Turns in Slice 1)
- **PgUp/PgDown:** scrollen

## Slice 1 (T-1024)

- Layout, Editor, Verlauf, Dry-Run, Live-Turns im Hintergrund-Thread
  (Status „läuft …“ / „läuft (neu) …“).
- Multi-Turn teilt dieselbe Brain-Konversation, bis Ctrl+N.
- Kein Streaming-Delta, keine Tool-Leiste (Slice 2+).

## Nicht-Ziele (Slice 1)

- `webagent tui` / `repl` / Web-Default nicht ändern.
- Keine erfundenen Token-Zähler.
- API-Bridge/`WEBAGENT_CONTINUE_PROVIDER_CHAT` (T-1019) bleibt eigener Pfad.
