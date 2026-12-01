**Referenz.** Design zu GitHub Issue #116 und Task T-1024; Stand in `docs/CURRENT_WORK.md`.

# Terminal-Chat-UI (OpenCode/Pi-Anlehnung)

## Ziel

Vollbild-Terminal-Chat getrennt von `webagent tui` (Pool/Wand/Bench) und
`webagent repl` (zeilenorientiert). Default bleibt die Web-UI.

## Befehl

`webagent chat [--brain auto] [--headless] [--dry-run]`

- Erfordert Build mit `--features tui` (ratatui/crossterm).
- `--dry-run`: keine Browser-Session; Antwort ist Echo (Tests/Demo).

## Laufzeit-Wiederverwendung

Turns nutzen `repl::isolated_query` (gleicher Pfad wie Swarm/Self-Research:
`WebBrainBackend`, Timeouts, Circuit-Breaker). Kein zweiter Session-Store.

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
- **Esc:** beenden (kein harter Abbruch eines laufenden Turns in Slice 1)
- **PgUp/PgDown:** scrollen

## Slice 1 (T-1024)

- Layout, Editor, Verlauf, Dry-Run, ein Live-Turn pro Eingabe (blockierend im
  Hintergrund-Thread mit Status „läuft …“).
- Kein Streaming-Delta, keine Tool-Leiste (Slice 2+).

## Nicht-Ziele (Slice 1)

- `webagent tui` / `repl` / Web-Default nicht ändern.
- Keine erfundenen Token-Zähler.