# SDLC-Dogfooding — Arbeitsauftrag (Linux) für `teamleiter`

**Archiv:** Abgeleiteter Arbeitsauftrag vom 2026-12-16; maßgeblich sind GOALS.md und der aktuelle Stand.

> Abgeleitet aus `goal_aider.md` (§4.3, §6, §7, §9, §13) am 2026-12-16 für den
> Linux-Betrieb. Ersetzt die gelöschte `sdlc-dogfooding-goal.md` (veraltete
> `sdlc.md`-Referenz, falscher Rollenname `webagent-rust_coder`).
> Maßgebliche Projektvorgaben bleiben `AGENTS.md`, `START_HERE.md`,
> `docs/WORK_CONTRACT.md` §4 und `docs/TASKBOARD.json`.

## 1. Ziel

Das WebAgent-Team (`teamleiter` + Worker) führt auf **Linux** einen
vollständigen, nachweislich erfolgreichen Agentic-SDLC-Lauf durch — von
Bestandsaufnahme über Implementierung, Review, Tests und Doku bis zur
unabhängigen Abnahme. Alle Schritte benötigen überprüfbare Belege, keine
Behauptungen.

**Arbeitsgegenstand (entschieden nach goal_aider.md §4.3 Stufe 2/5):**
„Linux-Dogfooding-Fähigkeit" — der Dogfooding-Betrieb ist bisher nur für
Windows dokumentiert (`goal_aider.md` verweist auf `C:\Users\lonov\...`,
`dogfooding.md` existiert hier nicht; `~/webagent` ist leer). Der Lauf
fertigt diese Linux-Fähigkeit an: lauffähige Bridge + Agenten unter Linux,
Linux-Runbook-Beleg und ein vollständiger SDLC-Zyklus mit Ship-Welle nach
Freigabe.

**Nicht-Ziele:** keine Refactorings außerhalb des Scopes; keine Änderung an
`AGENTS.md`/`START_HERE.md`; keine Windows-spezifische Härtung anfassen;
fremde uncommittete Arbeit (gestagte Changes zu `goal_aider.md`) nicht
überschreiben oder committen.

## 2. Verbindliche Vorgaben

- `AGENTS.md` (zwölf Arbeitsdirektiven) und projektspezifische Regeln.
- `START_HERE.md`, `GOALS.md`, `docs/WORK_CONTRACT.md` §4 (Abnahme-Checkliste).
- `docs/CURRENT_WORK.md` + `.json` — operativer Wahrheitsstand;
  `docs/TASKBOARD.json` — Claim-Quelle.
- **Es gibt keine `sdlc.md`.** Verweise darauf in Alt-Dokumenten ignorieren.
- `done` = Branch ist in `master` gemergt (`git branch --merged master`).
- Keine Pushes, PRs, Merges, Tags, Releases oder Deployments ohne ausdrückliche
  Nutzerfreigabe (goal_aider.md §4.2/§11).
- Keine Secrets/Tokens in Doku, Logs oder Belegen; `data/` nie committen.

## 3. Rollen (konfigurierte Namen — Konfiguration schlägt Doku)

| Agent | Verantwortung |
|---|---|
| `teamleiter` | Operative Gesamtleitung, Delegation, Evaluierung, Abschlussbericht |
| `designer` | Architektur, Analyse, Implementierungsdesign |
| `rust_coder` | Implementierung und Codekorrekturen |
| `reviewer` | Unabhängiges Code-Review (bindet finalen Implementierungs-Commit) |
| `acceptance_agent` | Unabhängige Abnahme gegen `WORK_CONTRACT.md` §4 (bindet finalen HEAD) |
| `dokumentator` | Doku, `docs/CURRENT_WORK.md`/`.json`, Belege |
| `github_pfleger` | Taskboard, Commits, Push, PR, Release |

Vor der Planung die tatsächliche Rollenkonfiguration prüfen
(`~/webagent/data/agents/*.json` bzw. `WEBAGENT_ROOT`); Namensdrift aus
Alt-Dokumenten (`webagent-rust_coder`) ist History.

## 4. Linux-Umgebung (verifiziert am 2026-12-16)

| Was | Windows (bisher) | Linux (dieser Lauf) |
|---|---|---|
| Repo | `C:\Users\lonov\webagent-rs` | `/root/webagent-rs` |
| Nutzergeschriebene Daten | `%LOCALAPPDATA%\webagent` | `~/webagent` (Fallback in `config::paths::webagent_root_stable()`; Override per `WEBAGENT_ROOT`) |
| WebView | WebView2 (`WebView2Loader.dll`) | WebKitGTK (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libsoup-3.0-dev`, `pkg-config`) |
| Shell/Scripts | PowerShell 5.1 | bash; keine `pwsh`-Runbook-Teile voraussetzen |
| Bridge | `127.0.0.1:8788` | unverändert |
| Release-Asset | `webagent-windows-x86_64.exe` | `webagent-linux-x86_64` (Job `linux` in `.github/workflows/release.yml`, Build: `cargo build --locked --release --no-default-features --features tui,webview`, strip + sha256) |
| Toolchain | stable-x86_64-pc-windows-gnu | rustc/cargo 1.100.1 unter `~/.cargo/bin` (in `PATH` aufnehmen) |

## 5. Phasen (parallel wo Abhängigkeiten es erlauben)

### Phase 0 — Bestandsaufnahme und Arbeitsfähigkeit (teamleiter)
- Repo-Zustand: Branch, HEAD, Worktrees, `git status` (gestagte Fremdarbeit
  dokumentieren, nicht anfassen).
- **Linux-Voraussetzungen herstellen/prüfen:** WebKitGTK-Pakete installiert?
  `cargo check --no-default-features --features tui,webview` grün?
  Agenten-Konfiguration unter `~/webagent/data/agents/` vorhanden oder
  anlegen (Name, Brain, Rolle)? Bridge `/health` auf 8788?
- Delegation nachweislich funktionsfähig (`message_agent` an sich selbst als
  Smoke-Test zulässig, wenn dokumentiert).
- **Claim** im Taskboard + Entscheidungsprotokoll nach goal_aider.md §4.4
  (Arbeitsgegenstand, Quelle, Dateigrenze, Branch, Gates, Fertigkriterium).

### Phase 1 — Design (designer, parallel: dokumentator/github_pfleger inventarisieren)
- Linux-Runbook-Entwurf (Ersatz für das fehlende `dogfooding.md`): Dienste,
  Start Befehle, Fenster/Beobachtung, Fehlerbilder unter Linux.
- Bestandsprüfung (`rg`): was existiert bereits (Gates, CI, release.yml)?
  Bestand erweitern, keinen Doppelbau.

### Phase 2 — Implementierung (rust_coder)
- Kleiner, testbarer Scope (1–3 Dateien) aus Phase-1-Design, z. B.
  Linux-Pfad-Ermittlung/Diagnose oder Runbook-Beleg im Repo — **entscheidet
  der Arbeitsauftragsemfänger nach §4.3-Leiter**, nicht der Nutzer.
- Commits auf benanntem Feature-Branch (`feature/T-<id>-<thema>` nach
  `docs/GIT_GLOSSAR.md`), kleine Scheiben.

### Phase 3 — Gates (Controller, nicht das Modell)
- `cargo fmt --all -- --check`
- `cargo test --lib` (bzw. fokussierte Packages) — Exit-Code **und**
  erwartete Testnamen.
- `cargo clippy --all-targets -- -D warnings`
- `cargo check --no-default-features` (CI-Zweig ohne WebView)
- Vorbestehende Fehler (T-1059-Invariante, `test_env_multiplier`,
  flaky `account_slots` bei Parallellauf) als vorbestehend dokumentieren.

### Phase 4 — Unabhängiges Review (reviewer)
- `REVIEW_OK` oder konkrete Findings; Reviewer bindet den finalen
  Implementierungs-Commit. Fix-Runde bis alle Findings geschlossen.

### Phase 5 — Doku + Board (dokumentator, github_pfleger — parallel zu 4)
- `docs/CURRENT_WORK.md` **und** `.json` im selben Merge (Ship-Welle-Policy,
  `AGENTS.md` §5a). Belege hash-pinnen (SHA-256, Messdatum, Methode).
- Taskboard konsistent: `claimed`/`in_progress` bis Merge; Abnahme meldet
  „Integration pending", solange nicht gemergt.

### Phase 6 — Ship-Welle (github_pfleger, **erst nach Freigabe**)
- Merge-Commit nach `master` (Tree-Gleichheit prüfen, kein squash/rewrite),
  Tag `v*`, GitHub-Release mit `webagent-linux-x86_64`-Asset + `.sha256`.
- Deploy ausschließlich aus dem Release-Asset, nie aus lokalem Build.

### Phase 7 — Unabhängige Abnahme (acceptance_agent)
- Gegen `docs/WORK_CONTRACT.md` §4, gebunden an finalen HEAD.

### Phase 8 — Abschlussbericht (teamleiter)
- Belegkette, Delegationen (wer/wie oft/Ergebnis), Gate-Zahlen, Review- und
  Abnahme-Verdikt, offene Risiken. Klassifikation: erfolgreich abgeschlossen /
  teilweise abgeschlossen / blockiert — ehrlich, nicht weggeredet.

## 6. Harness-Regeln (verbindlich, aus goal_aider.md §9)

- Worker-Cap: max. **8 rohe** `message_agent`-Versuche pro Turn (alle Versuche
  zählen: Erfolg, Fehlschlag, Verweigerung).
- **Terminalregel:** erster fehlgeschlagener/verweigerter Worker ist terminal
  für diesen Lauf.
- Jeder rohe Versuch wird tracing-pflichtig erfasst (auch malformed,
  unknown target, cap-rejected).
- Cargo-Offline-Zwang wo sinnvoll; `cargo fmt` separat (kein `--offline`).
- JSON-Dispatch immer als Datei (`--data-binary @file`), Nachrichten an
  `teamleiter` kurz halten (Prompt-Budget inkl. Tool-Framing; Limits in
  `config/limits.rs` nachsehen).
- Kein Publish aus dem Lauf heraus; Merge/Tag/Release/Deploy erst nach grünen
  Gates **und** unabhängigem `APPROVED`.

## 7. Fehlerbehandlung und Wiederaufnahme

- Technischer Fehler → kleinste reproduzierbare Korrektur, Regressionstest,
  dokumentieren, Lauf fortsetzen.
- Fachlicher Fehler → `teamleiter` delegieren/korrigieren/aufteilen.
- Freigabe-/Sicherheitsblockade → nicht umgehen, dokumentieren, Freigabe
  einholen.
- Nach Neustart: tatsächlichen Stand prüfen (Commits, Board, Transkripte,
  Belege); keine doppelten Delegationen; keine Endlosschleifen (nach 2
  blockierten Antworten kein dritter identischer Dispatch).

## 8. Nachweise (Pflicht)

- Delegations-/Run-Belege (Transkripte, Runs), Diff/Commits auf benanntem
  Branch, Gate-Protokolle mit Exit-Codes und erwarteten Testnamen,
  Review- und Abnahme-Verdikt, aktualisierte `CURRENT_WORK.md`/`.json` und
  `TASKBOARD.json`, Abschlussbericht. Hashes für Artefakte und Logs.

## 9. Nächster Schritt

`teamleiter` bestätigt Erhalt, legt Phase-0-Bestand auf (inkl. Linux-
Voraussetzungsprüfung aus §4), erstellt das Entscheidungsprotokoll und
delegiert weiter. Der Nutzer wird **nicht** nach Dateien, Scope oder Branch
gefragt — nur nach den Ausnahmen in goal_aider.md §4.2 (Freigaben,
Zugangsdaten, Kosten).
