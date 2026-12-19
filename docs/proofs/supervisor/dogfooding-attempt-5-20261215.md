# Dogfooding-Versuch 5 — unvollständiger SDLC-Lauf

**Referenz:** Historischer Versuchsbeleg; der laufende Stand steht in `docs/CURRENT_WORK.md`.

**Datum:** 2026-12-15

**Klassifikation:** `incomplete_not_accepted_not_successful_sdlc`

**Maschinenlesbarer Beleg:** [dogfooding-attempt-5-20261215.json](dogfooding-attempt-5-20261215.json)

**JSON-SHA-256:** `d25d6ef92c755899d2ac5da4d535deb25c13d6c7d977cd51e5ff614bf0666413`

**Konsistenzprüfung:** [dogfooding-attempt-5-consistency-20261215.json](dogfooding-attempt-5-consistency-20261215.json), SHA-256 `62dc8a41aa81db6a50b17de9ee180de97faa245c3810eebf90dfcd4c88ccc532` (alle 28 Prüfungen bestanden)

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
- Tatsächlich gestartete Worker-Aufrufe: **12**; davon **8 erfolgreich** und
  **4 fehlgeschlagen**
  - `designer`: 4 gestartet / 3 erfolgreich
  - `dokumentator`: 4 gestartet / 3 erfolgreich
  - `github_pfleger`: 3 gestartet / 2 erfolgreich
  - `rust_coder`: 1 gestartet / 0 erfolgreich
  - `reviewer`: 0 gestartet
  - `acceptance_agent`: 0 gestartet
- `rust_coder` wurde also **einmal versucht und scheiterte**. `reviewer` und
  `acceptance_agent` wurden **nie aufgerufen**.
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
`AgentDelegation` erst **nach** einem erfolgreichen Workerlauf an. Die
Rollentranskript-Deltas enthalten daher jeweils einen Peer-Prompt vor dem
Workerlauf, aber nur bei Erfolg eine Agent-Antwort. Daraus lassen sich exakt
zwölf gestartete Aufrufe, acht Erfolge und vier Fehlschläge rekonstruieren:

- `designer`: Task `SDLC-DOGF-01` fehlgeschlagen
- `dokumentator`: Task `SDLC-20261214-211351-DOCS-INIT` fehlgeschlagen
- `github_pfleger`: Task `SDLC-DOGFOODING-STEP1-BOARD` fehlgeschlagen
- `rust_coder`: Task `SDLC-DOGF-01-CODE` fehlgeschlagen

Der rohe Orchestrator-Tool-Trace wurde nicht gespeichert. Das globale
Interleaving und die individuelle Ursache von drei Fehlversuchen bleiben
daher unbekannt. Die `max_rounds=12`-Beobachtung stammt sehr wahrscheinlich
aus dem `rust_coder`-Worker, ist aber nicht rollensicher beweisbar.

`max_rounds=12` stammt aus einem Workerpfad; es ist kein Beleg, dass der
24-Runden-Orchestrator selbst ausgeschöpft wurde. Das Launcher-Log enthält
neun `post-send`-Zyklen der Teamleiter-Session, also ungefähr neun von 24
Orchestrator-Runden.

Zusätzlich meldete der Lauf zweimal einen Windows-Profil-Lock beim
Self-Research-Start (`os error 32`, Runs `20261214_233441` und
`20261214_235259`). Die Autoresearch-Werkzeuge liefen weiter; diese Lock-Fehler
sind ein sekundärer Harness-Befund, nicht der primäre SDLC-Blocker.

Es ist kein neuer Self-Research-Wiki-Eintrag für einen `20261214`-Lauf
erhalten. Der ausgewählte Brain-JSON-Kandidat entspricht dem historischen
Lauf `self-research-20261213-044159.md`. Ein „frischer Top-1 aus Versuch 5“
wäre daher überzogen.

Ein fehlgeschlagener Worker speichert seine Provider-Session nicht: Der
`run_worker_turn(...)?`-Fehlerpfad beendet die Funktion vor
`save_agent_session_url`. Ein Retry dieser Rolle beginnt folglich ohne den
verlorenen Provider-Thread.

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

Ein separater Read-only-Audit (`ses_d88f5e03effeFJA9cN6CE7Vn5u`) prüfte
Artefakte, Launcher-Semantik und Controller ohne Dateiänderung, Commit,
`webagent`-/Provider-Start oder externe Kontaktaufnahme.

**Empfehlung:** `CONTINUE_WITH_TIGHT_PROMPT`

Begründung:

- Das Orchestrator-Budget war mit ungefähr neun von 24 Runden nicht
  erschöpft.
- Der Prompt-Budget-Fix hielt; `prompt_zu_lang` trat nicht erneut auf.
- Zwölf Worker-Calls reichen für einen disziplinierten Restlauf mit maximal
  acht Calls und mindestens vier Calls Reserve.
- Eine Erhöhung des Call-Caps würde redundante oder fehlgeschlagene Aufrufe
  lediglich erlauben und behebt das beobachtete Worker-Round-Problem nicht.

Der Audit fand außerdem einen Fehler im bisherigen Controller: Er prüft nur
die Rollennamen der **aktuellen** HTTP-Antwort. Eine echte Fortsetzung würde
dadurch fälschlich als unvollständig und ein flacher Rollenaufruf fälschlich
als fertig gelten. Der Continuation-Controller muss deshalb attempt-übergreifend
semantisch prüfen: aggregierte Rollen, lokale Commits, Testbelege,
`REVIEW_OK`, Abnahmeurteil, Taskboard-/CURRENT_WORK-Wahrheit, sauberer Baum
und Cleanup. `summary.phase == "finished"` darf kein Erfolgskriterium sein.

## Abnahmegrenze

Die lokale Fortsetzung kann Implementierung, Tests, Review, Proofs und eine
unabhängige Abnahme mit **Integration ausstehend** abschließen. Der
WORK_CONTRACT-Status `done` nach Merge ist innerhalb der aktuellen
No-Merge-Grenze nicht wahrheitsgemäß erreichbar. Dafür ist später ein
separater, ausdrücklich freizugebender Integrationsschritt mit anschließender
finaler Abnahme erforderlich.
