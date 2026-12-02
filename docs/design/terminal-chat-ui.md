**Referenz.** Design zu GitHub Issue #116 und Tasks T-1024..T-1026; Stand in `docs/CURRENT_WORK.md`.

# Terminal-Chat-UI (OpenCode/Pi-Anlehnung)

## Ziel

Vollbild-Terminal-Chat getrennt von `webagent tui` (Pool/Wand/Bench) und
`webagent repl` (zeilenorientiert). Default bleibt die Web-UI.

## Befehl

`webagent chat [--brain auto] [--headless] [--dry-run]`

- Erfordert Build mit `--features tui` (ratatui/crossterm).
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
- Live-Brain-Chat über `PersistentQueryPool` emittiert keine Managed-Tool-
  Events (Chat ≠ AgentController/API-Bridge-Tool-Loop). Die Leiste bleibt
  dann `tools: —`, bis künftig ein Event-Kanal angebunden wird.
- **Explizit deferred (optional später):** Anbinden der Agent-/Bridge-
  Tool-Events an `webagent chat`; expandierbare Mehrfach-Tool-Karten;
  Token-/Context-Metriken nur wenn das Backend sie wirklich liefert.

## Nicht-Ziele

- `webagent tui` / `repl` / Web-Default nicht umbauen oder vereinheitlichen.
- Keine erfundenen Token-Zähler.
- API-Bridge/`WEBAGENT_CONTINUE_PROVIDER_CHAT` (T-1019) bleibt eigener Pfad.
- Kein Architektur-Umbau, der Chat an den AgentController koppelt.
