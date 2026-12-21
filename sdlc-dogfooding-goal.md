**Referenz:** T-1102 — SDLC-Dogfooding-Plan für `teamleiter` (T-1082 Greeting/Docs subset).

# SDLC-Dogfooding-Plan — Arbeitsauftrag für `teamleiter`

## 1. Ziel
WebAgent führt als autonomes Team einen vollständigen, nachweislich erfolgreichen Agentic-SDLC-Lauf an einer echten, selbst gewählten Verbesserung des eigenen Systems durch — von Recherche über Implementierung, Review, Tests, Doku bis zur unabhängigen Abnahme. Alle Schritte benötigen überprüfbare Belege.

## 2. Verbindliche Vorgaben
- `AGENTS.md` (12 Direktiven) und projektspezifische Regeln gelten unverändert.
- `docs/SDLC-DOGFOODING.md` und `GOALS.md` (G-003) sind die maßgebliche Grundlage.
- `docs/WORK_CONTRACT.md` §4 (Inspektor-Checkliste) gilt für die Abnahme.
- `done` = Branch ist in `master` gemergt (`git branch --merged master`).
- Keine Deployments, Releases, Tags oder Pushes ohne ausdrückliche Nutzerfreigabe.
- Keine Secrets/Tokens in Doku oder Logs.

## 3. Rollen (Namen aus der Konfiguration; die Tabelle ist generisch)
| Agent | Verantwortung |
|---|---|
| `teamleiter` | Operative Gesamtleitung, Koordination, Abschlussbericht |
| `designer` | Architektur, Analyse, Implementierungsplanung |
| `webagent-rust_coder` | Implementierung, Codekorrekturen |
| `reviewer` | Unabhängiges Code-Review |
| `acceptance_agent` | Unabhängige Gesamtabnahme |
| `dokumentator` | Dokumentation, Proofs, CURRENT_WORK |
| `github_pfleger` | Taskboard, GitHub, Claims |

## 4. Phasen (parallel wo möglich)

### Phase 0 — Bestandsaufnahme (jetzt)
- `teamleiter` liest `AGENTS.md`, `START_HERE.md`, `docs/SDLC-DOGFOODING.md`, `docs/CURRENT_WORK.md`, `docs/TASKBOARD.json`.
- Prüft Git-Branch, Commit, Working Tree, offene Änderungen.
- Prüft Erreichbarkeit und Delegationsfähigkeit (`message_agent`).

### Phase 1 — Thema wählen & planen (parallel)
- `designer`, `dokumentator`, `github_pfleger` analysieren den Bestand parallel.
- Wählen ein freies/pausiertes Taskboard-Thema oder schlagen ein neues Improvement vor.
- `dokumentator` prüft Doku-/Board-Stand.

### Phase 2 — Recherche & Auswahl
- `teamleiter` führt `autoresearch-self`-Recherche durch.
- Bewertet und wählt ein Improvement (begründet).

### Phase 3 — Architekturplan
- `designer` legt Implementierungsplan vor; Abhängigkeiten einhalten.

### Phase 4 — Implementierung
- `webagent-rust_coder` implementiert auf eigenem Branch (Scope aus `docs/TASKBOARD.json`).

### Phase 5 — Review
- `reviewer` prüft unabhängig.
- Findings werden behoben; Review wiederholt bis `REVIEW_OK`.

### Phase 6 — Tests
- `cargo test --lib` grün.
- `cargo clippy --all-targets -- -D warnings` grün.

### Phase 7 — Doku & Board (parallel zu 6)
- `dokumentator`: `docs/CURRENT_WORK.md`/`.json` + Proofs aktualisieren.
- `github_pfleger`: Claim, Branch, PR-Pflege im Rahmen der Freigaben.

### Phase 8 — Unabhängige Abnahme
- `acceptance_agent` prüft gegen `WORK_CONTRACT.md` §4 + diesen Plan.

### Phase 9 — Abschlussbericht
- `teamleiter` erstellt Bericht mit Belegen (Logs, Diffs, Exit-Codes, Review, Acceptance).

## 5. Nachweise (Pflicht)
- Delegations- und Run-Belege (Session-Logs, `launcher_delegation`-Einträge)
- Diffs/Commits auf benanntem Branch
- Testergebnisse mit Exit-Codes
- Review- und Acceptance-Ergebnis
- Aktualisierte `docs/CURRENT_WORK.md`/`.json` und `docs/TASKBOARD.json`
- Abschlussbericht

## 6. Fehlerbehandlung & Wiederaufnahme
- Bei technischem Fehler: Ursache beheben, Lauf fortsetzen, Zustand in `docs/CURRENT_WORK.md` festhalten.
- Keine Endlosschleifen; bei systematischem Fehler eskalieren.
- Parallele Arbeit nur über disjunkte Dateien/Branches/Worktrees.

## 7. Nächster Schritt
`teamleiter` bestätigt den Erhalt dieses Plans und legt seinen Plan, die vorgesehenen Delegationen und Abhängigkeiten vor.
