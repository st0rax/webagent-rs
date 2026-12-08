**Referenz.** Design zu GitHub Issue #116 und Tasks T-1024..T-1026; Stand in `docs/CURRENT_WORK.md`.

# Terminal-Chat-UI (OpenCode/Pi-Anlehnung)

## Ziel

Vollbild-Terminal-Chat getrennt von `webagent tui` (Pool/Wand/Bench) und
`webagent repl` (zeilenorientiert). Default bleibt die Web-UI.

## Befehl

`webagent chat [--brain auto] [--headless] [--dry-run] [--no-tools]`

- Erfordert Build mit `--features tui` (ratatui/crossterm).
- Default: Coding-Agent mit lokalen Tools (read/bash/edit/write).
- `--no-tools`: reiner Q&A ohne Tool-Loop.
- `--dry-run`: keine Browser-Session; Antwort ist Echo mit simuliertem Streaming
  und simulierten Tool-Phasen (Slice 3).

## Laufzeit / Konversations-Kontinuität

Turns laufen über einen **sessionfesten** `repl::PersistentQueryPool`:

- Erster erfolgreicher Turn bzw. nach **Ctrl+N**: `query_fresh_streaming` → Provider-`new_chat`.
- Weitere Turns in derselben Session: `query_continue_streaming` → **kein** `new_chat`.
- Browser/Profil bleiben zwischen Turns stehen (Worker-Thread pro Brain).
- Soft-Cancel (ESC) beendet nur den Wait; **kein** Browser-`stop`, Continuity bleibt
  erhalten, sofern zuvor mindestens ein Turn erfolgreich war.

**Nicht** `repl::isolated_query`: die ist für Swarm/Self-Research gedacht und
startet bewusst jedes Mal `start → new_chat → send → stop`. UI-only-Historie
ohne Provider-Fortsetzung wäre eine Scheinkontinuität.

Timeouts und Circuit-Breaker bleiben dieselben wie im Pool-Pfad. Kein zweiter
Session-Store. Soft-Cancel zählt nicht als Circuit-Failure.

## UI-Layout

```
┌─ brain · status ─────────────────────────────┐
│ Transcript (scrollbar, live Partials)         │
│                                               │
├─ tools: name[phase] · …  (Tab = Detail) ─────┤
├─ input (multiline) ──────────────────────────┤
│ footer: shortcuts                             │
└───────────────────────────────────────────────┘
```

- **Enter:** senden (wenn nicht `Shift`)
- **Shift+Enter:** Zeilenumbruch
- **Ctrl+N:** neue Provider-Konversation (nächster Turn = Fresh)
- **Tab:** Tool-Detailzeile ein/aus
- **Esc (idle):** App beenden
- **Esc / Ctrl+C (Turn läuft):** Soft-Cancel des laufenden Turns
- **PgUp/PgDown:** scrollen

## Slice 1 (T-1024)

- Layout, Editor, Verlauf, Dry-Run, Live-Turns im Hintergrund-Thread
  (Status „läuft …“ / „läuft (neu) …“).
- Multi-Turn teilt dieselbe Brain-Konversation, bis Ctrl+N.
- Kein Streaming-Delta, ESC beendete nur die App.

## Slice 2 (T-1025)

- Streaming: bereinigte Antwort-Snapshots als wachsende Assistenten-Zeile.
- Pool: `query_*_streaming` + `AtomicBool`-Cancel über
  `RelayBackend::relay_wait_response_streaming` (kein Session-Stop).
- ESC/Ctrl+C während Turn → `TURN_CANCELLED` / Status „abgebrochen“;
  Partial bleibt sichtbar; kein Continuity-Erfolg für diesen Turn.
- Dry-Run streamt Echo-Chunks und respektiert Cancel.

## Slice 3 (T-1026)

- Tool-Status-Leiste: `pending` / `running` / `ok` / `fail` / `cancel`.
- Kompakte Zeile `tools: name[phase] · …`; Tab klappt Detail der letzten
  Aktivität auf (kein zweites Panel, keine erfundenen Token-Zähler).
- Soft-Cancel markiert inflight Tools als `cancel`.
- Dry-Run simuliert `bash` + `read`-Zyklen vor dem Echo-Stream.
- Live-Brain-Chat über `PersistentQueryPool` emittiert Managed-Tool-Events
  über den Coding-Agent-Loop (`chat_agent`): `WEBAGENT_INFERENCE/1` vom Brain,
  lokale Ausführung von read/bash/edit/write, Ergebnisse als
  `[Client-Werkzeug-Ergebnis]` zurück. **Kein** `AgentController` / webagent/1.
- CLI: Default Tools an; `--no-tools` = reiner Q&A ohne Loop.
- **Weiter deferred:** expandierbare Mehrfach-Tool-Karten; Token-/Context-
  Metriken nur wenn das Backend sie wirklich liefert; MCP.

## Coding-Agent (Pi-Anlehnung)

```
Nutzerprompt (Fresh / nach Ctrl+N)
  → frame_prompt_with_tools einmal (Schemas + Umschlag)
Nutzerprompt (Continue) / Tool-Ergebnisse
  → nur Inhalt, kein erneuter System-/Tool-Rahmen
  → PersistentQueryPool Fresh/Continue + Streaming
  → parse_tool_response
  → bei tool_calls: ManagedToolRunner + UI-Phasen
  → Folgeprompt = tool_results_follow_up (max_rounds=12)
  → sonst Textabschluss
```

Ctrl+N setzt Provider-Chat und Tool-Registry zurück und erlaubt erneut Framing.
Soft-Cancel (ESC) bricht den Loop ab, Browser bleibt stehen.

## Nicht-Ziele

- `webagent tui` / `repl` / Web-Default / Launcher-Default nicht umbauen.
- Keine erfundenen Token-Zähler.
- API-Bridge/`WEBAGENT_CONTINUE_PROVIDER_CHAT` (T-1019) bleibt eigener Pfad.
- Keine Kopplung an den Plan/Act/Observe-`AgentController`.
