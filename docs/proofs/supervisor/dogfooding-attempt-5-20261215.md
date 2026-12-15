# Dogfooding-Versuch 5 — unvollständiger SDLC-Lauf

**Datum:** 2026-12-15

**Klassifikation:** `incomplete_not_accepted_not_successful_sdlc`

**Maschinenlesbarer Beleg:** [dogfooding-attempt-5-20261215.json](dogfooding-attempt-5-20261215.json)

**JSON-SHA-256:** `458f9373de932c8a3c8bba57ce4098d60dfd8d2a9d88cf8ce21bc133cda3756a`

**Konsistenzprüfung:** [dogfooding-attempt-5-consistency-20261215.json](dogfooding-attempt-5-consistency-20261215.json), SHA-256 `900aa9adb732bced4011444025718f87377a48bd079aeb5cad9caf9698c9aba3` (alle 17 Prüfungen bestanden)

## Ergebnis

Versuch 5 erreichte HTTP `200` und wiederholte den früheren
`prompt_zu_lang`-Fehler nicht. Der Lauf selektierte einen Kandidaten für ein
maximales Byte-Limit eingehender Brain-JSON-Antworten und erhielt dazu
mehrere Designer-, Dokumentator- und GitHub-Pfleger-Antworten. Er endete jedoch
vor Implementierung, Review und Abnahme.

Das ist **kein** erfolgreicher SDLC-Lauf und **keine** Abnahme.

## Delegationen

- Erfolgreich gespeichert: **8**
  - `designer`: 3
  - `dokumentator`: 3
  - `github_pfleger`: 2
- Ohne erfolgreiche Delegation: `rust_coder`, `reviewer`,
  `acceptance_agent`
- `tools_used`: `bash`, `message_agent`, `start_autoresearch_self`,
  `autoresearch_history`

`message_agent`-Aufrufe innerhalb eines geparsten Tool-Batches werden vom
Launcher sequenziell ausgeführt. Ein Batch ist deshalb kein Beleg für
tatsächliche Laufzeitparallelität.

## Nachgewiesene Grenze

Der Teamleiter meldete die Modellbeobachtungen:

```text
call_21: tool_error: Agent-Loop: max_rounds=12 erreicht ohne Textabschluss
call_22: tool_error: max_worker_calls=12 erreicht
```

Die Bezeichnungen `call_21` und `call_22` werden unverändert als sichtbare
Tool-Labels übernommen; die Artefakte belegen nicht, dass sie ordinale
Aufrufzähler sind.

Im lokalen Runtime-Stand sind die Grenzen so belegt:

- Worker-Runden: `DEFAULT_MAX_ROUNDS = 12`
  (`crates/webagent-api/src/agent_tools.rs:16`), verwendet in
  `crates/webagent-webui/src/launcher.rs:1128`.
- Orchestrator-Runden: `ORCHESTRATOR_MAX_ROUNDS = 24`
  (`crates/webagent-api/src/agent_tools.rs:19`), verwendet in
  `crates/webagent-webui/src/launcher.rs:1243`.
- Worker-Aufrufe je Teamleiter-Turn: `MAX_WORKER_CALLS_PER_TURN = 12`
  (`crates/webagent-webui/src/launcher.rs:1063`).

Der Launcher erhöht `worker_calls` **vor** dem Workerlauf und legt eine
`AgentDelegation` erst **nach** einem erfolgreichen Workerlauf an. Aus acht
erfolgreichen Delegationen und der gemeldeten Grenze `max_worker_calls=12`
folgt, dass zwölf Worker-Aufrufe versucht und vier fehlgeschlagen sind. Die
genaue Reihenfolge und Rollenzuordnung der vier Fehlversuche ist in den
lokalen Artefakten nicht dauerhaft enumeriert.

`max_rounds=12` stammt aus einem Workerpfad; es ist kein Beleg, dass der
24-Runden-Orchestrator selbst ausgeschöpft wurde.

Zusätzlich meldete der Lauf zweimal einen Windows-Profil-Lock beim
Self-Research-Start (`os error 32`, Runs `20261214_233441` und
`20261214_235259`). Die Autoresearch-Werkzeuge liefen weiter; diese Lock-Fehler
sind ein sekundärer Harness-Befund, nicht der primäre SDLC-Blocker.

## Provider-Session-Provenienz

Der Preflight um `2026-12-14T23:22:13Z` fand alle sieben
`*.session.json`-Referenzen abwesend. Das Launcher-Log belegt gleichwohl zu
Beginn des Laufs eine wiederhergestellene Teamleiter-Provider-Session und
danach Session-Wiederherstellungen der Worker. Die Artefakte erklären nicht,
wie die Resume-URL zwischen Preflight und erstem Relay verfügbar wurde. Der
Reset-Beleg ist erhalten, die vollständige Session-Frische für jeden Turn des
Versuchs 5 ist jedoch nicht unabhängig bewiesen.

## Ziel- und Git-Zustand

Der Ziel-Worktree blieb am erforderlichen Basisstand:

- Branch: `feature/SDLC-DOGF-01-brain-json-size-limit`
- HEAD: `6366324cc18df8ff212cb4f54e906056443ca7ee`
- Working Tree: sauber

Der benannte Branch existierte, enthielt aber weder Implementierung noch einen
Doku-/Proof-Commit. Für den selektierten Kandidaten existieren daher noch
keine fokussierten Regressionstests, kein `REVIEW_OK`, keine unabhängige
Acceptance und kein Taskboard-Abschluss.

## Cleanup und Schutzgrenzen

- Erfasster Prozessbaum: 9 PIDs
- Survivors nach Cleanup: **0**
- Neue Target-Runtime-Prozesse nach Cleanup: **0**
- `taskkill`-Exit `128`: mehrere Descendants waren bereits beendet; der
  Launcherbaum und der verbleibende WebView-Parent wurden beendet
- Unrelated API-Bridge PID `7056` blieb alive
- Dirty kanonischer Worktree blieb bei 29 Statuszeilen und dem korrigierten
  Roh-Porcelain-SHA-256
  `e356e47c69a24d937232564e146721e8fe7caa3ccfba9637520525c6b306793e`

## Wahrheitsgrenzen

Offen und nicht durch diesen Lauf geändert:

- F-2 ist offen und wurde in Versuch 5 nicht selektiert, implementiert oder
  bewiesen.
- Die Ursache des ursprünglichen Panics vom 2026-12-13 bleibt unbekannt.
- Der OpenCode-Supervisor lief mit `MiniMax-M3.1-Flash`, nicht mit dem im
  ursprünglichen Ziel geforderten `Mistral Large 4`.
- Es fand kein Push, Merge, Tag, Release, Deployment oder PR statt. Integration
  bleibt bis zur ausdrücklichen Nutzerfreigabe ausstehend.

## Unabhängige Prüfung

**Status:** ausstehend. Bis zum read-only Audit wird kein weiterer
`teamleiter`-Lauf gestartet und keine Budgetänderung als beschlossen
dargestellt.
