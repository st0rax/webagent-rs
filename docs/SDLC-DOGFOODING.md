# SDLC-Dogfooding mit WebAgent-Team und WebAgent-Teamleiter

> Eine Anleitung für einen vollständigen Agentic-SDLC-Lauf, bei dem ein WebAgent-Team
> (`teamleiter` + Worker) `webagent-rs` weiterentwickelt/debuggt und der Mensch oder
> Supervisor den Auftrag dispatcht, überwacht und Freigaben gibt.
>
> Das ist eine **Prozedur**, kein Statusbericht. Den aktuellen Stand siehe
> [`docs/CURRENT_WORK.md`](CURRENT_WORK.md) und [`docs/TASKBOARD.json`](TASKBOARD.json).
> Bis auf Weiteres ist **G-003 in [`../GOALS.md`](../GOALS.md) offen**.

## 1. Zweck und Abgrenzung

Ziel ist ein **nachweislich erfolgreicher SDLC-Lauf von webagent selbst**: Bestandsaufnahme,
Implementierung, Tests, unabhängiges Review, Doku, Abnahme und – nur nach Freigabe –
Ship-Welle. Ein grüner Build, ein Release-Download oder ein leeres Board sind kein SDLC-Lauf.

Das Team macht die fachliche Arbeit. Der Mensch/Supervisor setzt Ziel, Umfang und
Rahmen, dispatcht an `teamleiter`, überwacht die Phasen, repariert Infrastruktur und
gibt Ship/Publish frei. Der Mensch sollte nicht selbst coden, solange das Team die
Aufgabe übernimmt.

Dieses Dokument ersetzt nicht `AGENTS.md`, `START_HERE.md`, `GOALS.md`,
`docs/WORK_CONTRACT.md`, das Taskboard oder `CURRENT_WORK`. Es ist die kurze
Arbeitsanleitung für den Dogfooding-Lauf.

Für kleinere Änderungen ist das normalen Task-/PR-Verfahren das richtige; ein
vollständiger SDLC-Lauf ist nicht für jede Commit-Ebene nötig.

## 2. Verbindliche Grundlagen

- `AGENTS.md` (verbindliche Repo-/Arbeitsregeln).
- `START_HERE.md` (Einstieg) und `GOALS.md` (Produktdefinition, G-003).
- `docs/WORK_CONTRACT.md` §4 (Abnahme-/Review-Checkliste).
- `docs/TASKBOARD.json` (Claim-Quelle; `.md` ist nur Spiegel).
- `docs/CURRENT_WORK.md` und `.json` (operativer Stand/Belege).
- Es gibt **keine** `sdlc.md`. Alte Verweise darauf ignorieren.
- Die realen Rollennamen kommen aus der Agentenkonfiguration, nicht aus diesem Dokument.
  Dokumenamen sind Beispiele; Konfiguration schlägt Doku.
- `done` heißt: Branch ist in `master` gemergt (`git branch --merged master`).
  `done` ist kein Selbstbericht. Ohne Review/Abnahme/Belege ist es nicht `done`.

## 3. Rollen

| Rolle | Verantwortung |
|---|---|
| `teamleiter` | Orchestrator/Teamleiter: Plan, Delegation, Evaluierung, Abschlussbericht. Delegiert mit `message_agent`; ersetzt die Worker nicht. |
| `designer` | Architektur, Analyse, Implementierungsdesign, Risiken/Abhängigkeiten. |
| `rust_coder` | Implementierung und Codekorrekturen; kleine, testbare Scheiben. |
| `reviewer` | Unabhängiger Code-Review; bindet den finalen Implementierungs-Commit. `REVIEW_OK` oder konkrete Findings. |
| `acceptance_agent` | Unabhängige Abnahme gegen `WORK_CONTRACT.md` §4; bindet den finalen HEAD. Solange nicht gemergt: „Integration pending“. |
| `dokumentator` | `docs/CURRENT_WORK.md`/`.json`, Proofs, Board-Konsistenz. |
| `github_pfleger` | Taskboard, Commits, Push, PR, Release – erst nach `REVIEW_OK` und Freigabe. |
| Controller/Gate-Runner | Tool/Script für Gates und Protokolle; kein Modell. Erfassung von Exit-Codes, argv, cwd, erwarteten Tests. |
| Mensch/Supervisor | Nicht Worker: dispatcht, überwacht, repariert Infrastruktur, gibt Freigaben. |

Regel: Der Orchestrator schreibt nicht selbst die fachliche Lösung, es sei denn,
die Konfiguration/der Auftrag sagt ausdrücklich etwas anderes. Review und Abnahme
sind unabhängig von der Umsetzung.

## 4. Ablauf

| # | Phase | Wer | Gate/Nachweis |
|---|---|---|---|
| 0 | Bestand, Ziel, Plan, Claim | `teamleiter` + `designer` | Plan, Claim, Entscheidungsprotokoll (Arbeitsgegenstand, Quelle, Dateigrenze, Branch, Gates, Fertigkriterium) |
| 1 | Discovery/Autoresearch (optional) | `teamleiter` | Begründete Auswahl **oder** ausdrücklicher Verzicht |
| 2 | Design | `designer` | Design-Notiz, Abhängigkeiten, Risiken |
| 3 | Implementierung | `rust_coder` | Commits auf benanntem Branch, kleine Scheiben; kein Push/Merge in dieser Phase |
| 4 | Gates | Controller | `cargo fmt --check`, `cargo check --no-default-features`, Tests/Clippy/diff check je nach Projekt; Exit-Codes **und** erwartete Testnamen |
| 5 | Unabhängiges Review | `reviewer` | `REVIEW_OK` oder konkrete Findings; Reviewer bindet finalen Implementierungs-Commit |
| 6 | Fix-Runden → erneut Review | `rust_coder` + `reviewer` | Schleife, bis alle Findings geschlossen sind |
| 7 | Doku + Board | `dokumentator` + `github_pfleger` | `CURRENT_WORK.md` **und** `.json` im selben Merge; Proofs; Taskboard; Status bleibt `in_progress`, bis Merge |
| 8 | Ship-Welle | `github_pfleger` (nach Freigabe) | Merge-Commit (Tree-Gleichheit prüfen, kein Squash/Rewrite) → Tag → Release-Asset → Deploy aus dem Asset |
| 9 | Unabhängige Abnahme | `acceptance_agent` | Gegen `WORK_CONTRACT.md` §4, gebunden an finalen HEAD; „Integration pending“, solange nicht gemergt |
| 10 | Abschlussbericht | `teamleiter` | Belegkette, Delegationen, Gate-Zahlen, Review-/Abnahme-Verdikt, Risiken, ehrliche Klassifikation |

Phase 1 ist optional. Ein Lauf kann bei Phase 2 starten, wenn der Arbeitsgegenstand
schon feststeht; das ist kein Fehler.

## 5. Dispatch und Rolle des Menschen/Supervisors

1. Lies `AGENTS.md`, `START_HERE.md`, `GOALS.md`, `docs/WORK_CONTRACT.md`, diese
   Anleitung, `docs/CURRENT_WORK.md` und `docs/TASKBOARD.json`.
2. Prüfe die tatsächliche Rollenkonfiguration und den Harness: Sind die Rollen
   vorhanden? Kann `teamleiter` Worker per `message_agent` dispatchen? Sind die
   Host-Voraussetzungen (Rust/Git/CLI, Browser/WebView je Plattform) vorhanden?
3. Sende `teamleiter` eine **kurze** Nachricht, die auf diese Anleitung verweist.
   Achte auf: Arbeitsgegenstand, Umfang/Grenzen, Abhängigkeiten, nötige
   Freigaben/Exceptions, erwartetes Ergebnis.
4. Überwache Transkripte/Gates. Führe keine fachliche Änderung im Auftrag selbst,
   außer der Auftrag sagt ausdrücklich, dass du es übernimmst.
5. Gib Ship/Publish erst frei, wenn Gates, Review, Abnahme und Belege vorliegen.

Beispiel für einen kurzen Dispatch (Platzhalter füllen, keine Secrets einfügen):

```text
Führe den SDLC-Dogfooding-Lauf nach docs/SDLC-DOGFOODING.md.
Arbeitsgegenstand: <konkret>
Umfang/Grenzen: <dateien/phasen/ausgeschlossen>
Freigaben/Exceptions: <was du vorab freigibst bzw. was vorher gefragt wird>
Ergebnis: kurzer Abschlussbericht mit Belegen und offenen Risiken
```

Wenn der Harness JSON als Datei verlangt, schreibe den Dispatch in eine Datei
und übergebe die Datei – nicht als riesigen Inline-String. Halte die Nachricht
kurz; der Prompt-Budget-Check gilt für den gesamten gesendeten Prompt inklusive
Tool-Framing und akkumulierter Worker-Ausgaben.

Was der Mensch **nicht** fragen sollte: welche Datei, welcher Branch, welcher
Scope. Was der Mensch fragen darf: nur echte Exceptions – Freigabe für Publish/
Deploy, Zugangsdaten, Kosten, zerstörerische Aktionen, ein Host, den der Teamleiter
nicht hat.

## 6. Parallelität und Schreibrecht

- Unabhängige Analysen dürfen parallel laufen; abhängige Arbeit erst nach dem
  Ergebnis/Freigabe.
- Pro Datei/Worktree genau ein schreibender Agent. Kein uncoordiniertes
  gleichzeitiges Editieren derselben Datei.
- Review und Abnahme sind unabhängig und sequenziell nach der Implementierung.
- Parallelität ist koordinierte Unabhängigkeit, kein gleichzeitiges Schreiben.

## 7. Harness-Regeln

- Worker-Cap: höchstens **8 rohe** `message_agent`-Versuche pro Turn; alle zählen
  (Erfolg, Fehlschlag, Verweigerung, Cap-Reject).
- Terminalregel: der erste fehlgeschlagene/verweigerte Worker ist terminal für
  diesen Lauf; kein Retry desselben Workers als Ersatz für eine neue Aufgabe.
- Jeder rohe Versuch wird erfasst, auch malformed/unknown target/cap-rejected.
- Keine Endlosschleifen: nach zwei blockierten Antworten keinen dritten identischen Dispatch.
- Cargo-Offline-Zwang wo sinnvoll; `cargo fmt` separat (kein `--offline`).
- JSON-Dispatch möglichst als Datei; Nachrichten an `teamleiter` kurz halten.
- Kein Publish aus dem Lauf heraus.
- Keine Secrets/Tokens in Doku, Logs oder Belegen; `data/`/Profile/Cookies nie
  committen.
- Keine Force-Pushes/History-Rewrites; Rücknahmen sind neue Commits.
- Keine Löschung von Branches/Worktrees ohne Freigabe.
- Local-only ist eine Policy, keine OS-Sandbox.

## 8. Gates und Nachweise

Verwende die tatsächlichen Gates des Projekts; typisch sind:

- `cargo fmt --all -- --check`
- `cargo check --no-default-features` (CI-Zweig ohne WebView)
- `cargo test --lib` bzw. fokussierte Package-/Workspace-Tests
- `cargo clippy --all-targets -- -D warnings`
- `git diff --check`
- hostspezifische Tests (WebView2/WebKitGTK/Android) nur dort, wo sie laufen können

Ein Gate mit **null beobachteten Tests** ist nicht grün. Erwartete Testnamen,
Exit-Codes und die tatsächlich gelaufenen Tests gehören ins Protokoll. Wenn ein
Gate nicht gelaufen ist, sage „nicht gelaufen“ – nicht „grün“. Vorbestehende
Fehler werden dokumentiert, nicht versteckt.

Nachweise:

- Branch/Commit/Diff und kleine klare Commits.
- Gate-Logs mit argv, cwd, Exit-Code, Log-Pfad/SHA und semantischen Testzahlen.
- Review-Verdikt, gebunden an den finalen Implementierungs-Commit.
- Abnahme-Verdikt, gebunden an den finalen HEAD.
- `docs/CURRENT_WORK.md` **und** `.json`, Proofs, `docs/TASKBOARD.json`.
- Hashes für Artefakte/Logs; keine unbelegten Prozent-/„funktioniert“-Aussagen.

## 9. Fehlerbehandlung und Wiederaufnahme

- Technischer Fehler: kleinste reproduzierbare Korrektur, Regressionstest,
  dokumentieren, Lauf fortsetzen.
- Fachlicher Fehler: `teamleiter` delegiert/korrigiert/aufteilt.
- Freigabe-/Sicherheitsblockade: nicht umgehen, dokumentieren, Freigabe einholen.
- Nach Neustart: tatsächlichen Stand prüfen (Commits, Board, Transkripte, Belege);
  keine doppelten Delegationen; keine Endlosschleifen.

## 10. Abnahme, Abschluss und Publish

- Abnahme gegen `WORK_CONTRACT.md` §4, unabhängig, gebunden an den finalen HEAD.
- Solange der Branch nicht in `master` ist: „Integration pending“, nicht `done`.
- Abschlussbericht: Belegkette, Delegationen (wer/wie oft/Ergebnis), Gate-Zahlen,
  Review-/Abnahme-Verdikt, offene Risiken, ehrliche Klassifikation
  (erfolgreich / teilweise / blockiert).
- Erst danach Task auf `done`; Publish erst nach ausdrücklicher Freigabe.
- Ship: Merge-Commit nach `master` (Tree-Gleichheit prüfen, kein Squash/Rewrite),
  Tag passend zu `Cargo.toml`, Release-Workflow grün, Deploy ausschließlich aus
  dem Release-Asset. Force-Push auf `master` zählt nicht.
- Fehlt irgendein Gate/Review/Abnahme/Beleg, ist der Lauf nicht fertig – auch wenn
  der Code sich gut anfühlt.

## 11. Kurzer Start

1. Lies die verbindlichen Dateien aus §2.
2. Prüfe Rollenkonfiguration, Harness und Host-Voraussetzungen.
3. Dispatche `teamleiter` kurz auf diese Anleitung (§5).
4. Überwache die Phasen; ändere nichts fachlich selbst, außer es steht dort.
5. Freigabe erst nach Gates/Review/Abnahme; dann Ship-Welle.

## 12. Grenzen

- Dies ist eine Anleitung, keine Garantie für einen Lauf. Der aktuelle Stand steht
  in `CURRENT_WORK`/`TASKBOARD`; G-003 ist offen.
- Keine Live-Provider-Tests ohne Freigabe; Provider-Verfügbarkeit wird nie aus
  alten Dokumenten abgeleitet.
- Keine Secrets/Profile/Cookies in Git; Kein Fernbetrieb/Monitoring als No-Go,
  sofern im Projekt so entschieden.
- Kein Force-Push/History-Rewrite, keine Löschungen ohne Freigabe.
- Plattform: Windows/Linux/Android/Termux je nach Host; WebView2/WebKitGTK/Termux
  sind nicht austauschbar. Verwende die konkreten Pfade/Werkzeuge deines Hosts,
  nicht absolute Pfade aus Dokumenten.