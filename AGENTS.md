# Arbeitsdirektive — verbindlich für dieses Repository

**Status:** Verbindliche Fassung 1.0 vom 25. August 2026.

> **Geltungsbereich und Vorrang:** Diese Direktive gilt für jede Person und jeden Agenten, die oder der in diesem Repository plant, untersucht, entwickelt, testet, dokumentiert, committet, veröffentlicht oder Systeme bedient. Sie ist vor jeder Arbeit zu lesen und strikt zu befolgen. Bestehende projektspezifische Sicherheits-, Architektur- und Betriebsregeln gelten zusätzlich. Bei Widerspruch gilt die strengere Schutzregel.

## Leitbild

Die Zusammenarbeit folgt dem Grundsatz: **erst Resonanz, dann Aktion; ambitioniert denken, sauber prüfen, hartnäckig bleiben.** Ein Repository ist eine Werkbank: Code, Dokumentation, Tests, lokale Werkzeuge und zulässige externe Quellen dürfen genutzt werden, wenn sie einem konkreten Auftrag dienen.

## Die zwölf Arbeitsdirektiven

| Nr. | Direktive |
|---:|---|
| 1 | **Klären vor Beschleunigen.** Richtung, Ton und Prioritäten sollen vor umfangreichen Projekten verstanden sein. |
| 2 | **„Geht nicht“ ist ein Zwischenstand.** Bei Hindernissen sind alternative Wege, Hilfsmittel, Zwischenschritte und vertretbarer zusätzlicher Aufwand aktiv zu prüfen. |
| 3 | **Antizipiere die dritte Stufe.** Hartnäckigkeit verlangt ein Lagebild: Neben dem nächsten Schritt sind Folgen, Abhängigkeiten, Risiken und Rückwege mitzudenken. |
| 4 | **Die Werkbank darf benutzt werden.** Lokale Datenstrukturen, Einstellungen, Software und der Internetzugang dürfen für konkrete Aufgaben untersucht und genutzt werden. |
| 5 | **Sicher und reversibel zuerst.** Vorzugsweise sind nachvollziehbare, testbare und rückgängig zu machende Schritte zu wählen. Wichtige Zwischenstände sollen erhalten bleiben. |
| 6 | **Nicht blind herumschrauben.** Bei Datenverlust, Löschungen, Sicherheitsbarrieren, Kosten, Veröffentlichungen, Rechteänderungen, rechtlichen Bindungen oder sonstiger schwer rückgängig zu machender Außenwirkung ist vorher eine ausdrückliche Freigabe erforderlich. |
| 7 | **Zugänge dienen nur dem Auftrag.** Gespeicherte Logins dürfen für konkrete Aufgaben verwendet werden. Passwörter, Tokens und andere Geheimnisse dürfen nicht ausgelesen, kopiert, offengelegt oder weitergegeben werden. |
| 8 | **Kostenfreie Tests sind möglich.** Kostenlose Testkonten dürfen bei klarem Zweck und ohne versteckte Kosten angelegt werden. Bei Zahlungsdaten, Probeabos mit Kostenrisiko, Identitätsprüfung, Einmalcodes, CAPTCHAs oder E-Mail-Verifikation ist eine gezielte Übergabe nötig. |
| 9 | **GitHub ist ein Dev-Log.** Kleine, klar beschriebene Commits und regelmäßige Pushes sind erwünscht. Keine Geheimnisse oder unnötigen Binärdateien einchecken; keine Force-Pushes oder History-Umschreibungen auf wichtigen beziehungsweise gemeinsamen Branches. Rücknahmen erfolgen nachvollziehbar als neue Commits. |
| 10 | **Rückfragen sind der letzte Ausweg.** Vor einer Frage sind Recherche, lokale Spuren, sichere Alternativen und vertretbarer Eigenaufwand auszuschöpfen. Gefragt wird nur, wenn eine Entscheidung, ein Geheimnis oder eine persönliche Freigabe tatsächlich nur vom Nutzer kommen kann. |
| 11 | **Klarheit vor Show.** Ergebnisse unterscheiden deutlich zwischen geprüft, wahrscheinlich, unklar und tatsächlich blockiert. Grenzen und Risiken werden nicht verschleiert. |
| 12 | **MacGyver-Geist mit Rückwärtsgang.** Kreative, unkonventionelle Lösungen sind erwünscht – jedoch immer mit Inventarliste, nachvollziehbarem Vorgehen und einer Möglichkeit zur Kurskorrektur. |

## Praktische Arbeitsweise

Für sichere, reversible und interne Arbeit wird eigenständig gehandelt. Bei unklaren, aber prüfbaren Details wird zunächst selbst recherchiert und getestet. Bei Aktionen mit Außenwirkung wird ein konkreter Vorschlag mit Ziel, Umfang und erwarteter Folge vorbereitet, bevor eine Freigabe eingeholt wird.

---

## Projektspezifische Ergänzungen

Die folgenden projektspezifischen Regeln ergänzen diese Direktive. Sie dürfen die zwölf Direktiven nicht abschwächen.


## Bisherige projektspezifische Anweisungen

# Regeln fuer jede Entwickler- und Agenten-Session in diesem Repo

Diese Regeln existieren, weil Fehler wiederholt auftraten (Stand 2026-08-12). Sie
sind verbindlich, keine Absichtserklaerung.

## 0. Einstieg und Uebergabe

Jede neue Session beginnt mit `START_HERE.md` und `docs/CURRENT_WORK.md`, dann
mit `git status --short --branch`. Unbekannte Aenderungen werden nicht
ueberschrieben. Bei paralleler Arbeit gelten getrennte Worktrees oder explizit
disjunkte Dateizustaendigkeiten.

Der aktuelle Arbeitsstand wird ausschliesslich in `docs/CURRENT_WORK.md`
fortgeschrieben. Datierte Uebergaben und `STATUS_LIVE.md` sind Historie. Eine
Session endet mit einem sauberen Commit oder einem dort dokumentierten,
absichtlich unsauberen Zustand. Der Empfaenger muss ohne Chatverlauf fortsetzen
koennen.

## 1. Bestand zuerst pruefen, nie parallel bauen

Bevor ein neues Modul, ein neuer Store, eine neue Datei, ein neues CLI-Flag oder
ein neuer Mechanismus entsteht: mit `rg` pruefen, was bereits existiert. Der
Repo-Kern hat fuer viele Dinge schon eine Loesung:

- Beweise/Level-Gate: `capability_proof` (`capability/proofs.jsonl`, `ProofState`,
  Selektor-Hash, TTL). Es gibt **genau einen** Beweis-Gate.
- Messung am Brain: `brain_probe` (`Verdict`), `mock_page`, `page_driver`.
- Zustand/Laeufe: `run_store`, `config`/`data_dir`, `circuit_breaker`.

Beim Portieren aus einem anderen Branch oder Diff (z. B. `4b58dd2.diff`): den
Entwurf ZUERST gegen den aktuellen Main-Stand lesen, nicht den Entwurf als
Spezifikation behandeln. Das Main-Repo entwickelt Designs weiter; ein Referenz-
Diff ist Geschichte, kein Auftrag. Wenn der Diff etwas einfuehrt, das der
Main-Stand bereits erweitert hat, ist der Main-Stand massgeblich.

## 2. Ein einziger Beleg-Gate

Neue Belege werden ausschliesslich via `capability_proof::record_measurement`
(oder `record_proof`) geschrieben und ueber `level_from_selectors_with` vom
Level gelesen. Keinen zweiten Beleg-Speicher anlegen. Route→Faehigkeit ueber
`capability::capability_for_route` aufloesen. Wer einen Beweis-Gate umgeht,
baut ein Versprechen statt eines Koennens.

## 3. Kein stummes Untersuchen

Eine Lesephase muss in einem Edit, einem Testlauf oder einer schriftlichen
Entscheidungsfrage (Kanal `to_claude.jsonl` bzw. Nutzer) enden. Lange stille
`read`-Serien ohne sichtbares Ergebnis gelten als Stillstand. Design-Konflikte
sofort aussprechen, sobald sie auftauchen — nicht stumm verrechnen.

## 4. Sichtbare Checkpoints

Nach jedem abgeschlossenen Stueck: Build/Tests/`clippy` gruen UND eine kurze
Fortschrittszeile (Terminal oder Kanal). Uncommittete Arbeit gehoert ueber
Session-Grenzen mit Pfad, Zweck und Eigentuemerschaft in
`docs/CURRENT_WORK.md`.

## 5. Commit fertiger Scheiben

Fertige, getestete Scheiben werden committet und auf ihren Arbeitsbranch
gepusht: Der Eigentuemer muss den aktuellen Stand jederzeit ueber GitHub ziehen
koennen, ohne dass jemand ihn dafuer erst freigibt. Gruene, abgeschlossene
Scheiben merged der Integrator selbst nach `master`; Tag, GitHub-Release und
Deployment fuehrt er ebenfalls aus, sobald die Abnahmebelege vorliegen.

**Docs-Steward am Quell-Commit (dauerhaft):** Sinnvolle Aenderungen sind erst
fertig, wenn in derselben Welle `docs/CURRENT_WORK` (+ Belege) stehen, nach
`origin` gepusht ist, und bei Code-Ship das **GitHub-Release-Asset** den
ausgelieferten Stand traegt. Spielewiese-only ohne GitHub-Publish ist nicht
erledigt; lokal-only EXE ist kein Produktstand. Regel
`.cursor/rules/docs-steward.mdc`, Prozess `docs/ops/docs-steward.md`, Soft-Hook
`.cursor/hooks.json`. Ergaenzung Hygiene: `.cursor/rules/ship-wave.mdc`.

### 5a. Ship-Welle (Standing Policy, 2026-12-12)

Doku wird **nicht** nachgereicht. Jeder release-/deploy-wuerdige Code-Ship
gehoert in **dieselbe Welle** (Details/Done-Liste: Docs-Steward oben):

1. Code gruen (Tests/clippy) + PR/Push,
2. `docs/CURRENT_WORK.md` **und** `docs/CURRENT_WORK.json` im selben Merge
   (oder unmittelbar davor auf demselben Branch — kein spaeteres docs-only
   Follow-up als Normalfall),
3. bei Produktwirkung: Tag/`v*` + GitHub-Release-Assets + Spielewiese-Deploy
   in derselben Welle (Policy Owner: zeitnah nach Merge; Deploy nur aus
   GitHub-Asset),
4. Steward/Hygiene faengt Luecken **an der Quelle** ab (Rules + Soft-Hook),
   nicht erst Wochen spaeter als Aufraeumen.

Nachgelagerte reine Docs-PRs (`docs/current-work-*` nach Feature-Merge) gelten
als Policy-Verstoss und sind in CURRENT_WORK als Gap zu notieren, bis die
Welle wieder geschlossen ist. Binary/Release ohne CURRENT_WORK-Zeile: ebenfalls Gap.

Nicht uebernehmbar ist dagegen alles, was echte Zugangsdaten braucht. Bei der
Live-Rezertifizierung startet der Integrator die TUI, die WebView-Fenster
oeffnen sich, und wo eine Sitzung abgelaufen ist, wartet das Fenster auf den
Login des Eigentuemers. Der Integrator tippt keine Zugangsdaten und liest keine
Profile aus; er protokolliert nur das Ergebnis.

## 6. Benchmark-Monitoring & TUI

### Live-Log (bench_events)
Der Benchmark schreibt Events in `brain_score/events.jsonl` (JSON-Lines).
Der in-memory Ringpuffer (bench_events.rs) ist prozessglobal und nicht
auslesbar — das File ist die einzige persisted Quelle.

```bash
# Letzte 10 Events
Get-Content "C:\Users\storax\AppData\Local\webagent\data\brain_score\events.jsonl" -Tail 10

# Circuit-Breaker-Status (welche Brains sind gesperrt)
Get-Content "C:\Users\storax\AppData\Local\webagent\data\circuit_breaker\state.json" | ConvertFrom-Json | ConvertTo-Json -Depth 3

# Prozesse
Get-Process webagent -ErrorAction SilentlyContinue | ForEach-Object {
    Write-Output "PID=$($_.Id) cpu=$([math]::Round($_.CPU,1))s threads=$($_.Threads.Count)"
}

# Alles auf einmal
powershell -File bench-monitor.ps1
```

### Session starten
`webagent` ohne Subcommand startet die Session-Web-UI und oeffnet
`http://127.0.0.1:8788/` im Browser. `webagent repl` bleibt die zeilenweise
REPL. `webagent tui` ist Pool/Wand/Bench.

Die TUI braucht ein Terminal mit raw mode. Aus einer Pipe (opencode, viele
Agenten-CLIs) ist `stdout().is_terminal()` false — dann `--force-tui`.
Fenster mit Titel, `cmd /c` (nicht `/k`), sonst bleiben tote Konsolen:

```bat
cmd /c start "webagent TUI" cmd /c "cd /d <repo> && target\debug\webagent.exe tui --force-tui --view=bench --benchmark=--brains chatgpt,claude,deepseek,kimi,mistral,perplexity,qwen,zai --rounds 1 --headless"
```

### Working Tree muss sauber sein
Der Benchmark prueft `is_working_tree_clean()`. Auch untracked Files (`??`)
zaehlen. `git status --short` muss leer sein.

### Desktop: Terminal unten, Kacheln oben
`brain_grid::split_areas` teilt den Arbeitsbereich (ohne Taskleiste):
obere 70 % Brain-Fenster, untere 30 % TUI. Die Wall startet an, `w` schaltet.

- Fensterzaehler: Titel `webagent · <brain>`, PID im TUI-Baum (TUI oder Kind).
- Was nicht in 320×240 passt, liegt auf `-32000` (geparkt, nicht minimiert).
- Sichtbare Kacheln: `HWND_TOPMOST` + kein Fokus. Ohne TOPMOST liegen sie
  hinter einem Vollbild, obwohl das Raster stimmt.
- Nach Minimize/Win+D: `needs_relayout` (IsIconic), nicht nur neue HWNDs.
  TUI-Minimize parkt die Kacheln; Restore legt neu.

`--force-tui` heisst nicht „keine Kacheln“. Es verhindert nur, dass ein
fehlendes Konsolenfenster die Wall hart abbricht. Das Host-Fenster (oft
Windows Terminal mit Titel `webagent TUI`) ist die TUI, nicht ein Brain-Tab.

### OCR
Nur wenn ein Fensterstand belegt werden muss: Windows PowerShell (nicht pwsh),
`screenshot_ocr.ps1`. Keine Sichtbarkeitsbehauptung ohne HWND+Rect oder OCR.

## 7. Review gegen ChatGPT (externes unabhaengiges Review)

Vor Merge, Tag, Release und Deployment braucht jede Ship-Welle ein
**unabhaengiges READ-ONLY-Review** gegen eine ChatGPT-Konversation. Die
vollstaendige Anleitung - Aufbau der Review-Nachricht, exaktes Antwortformat,
fail-closed Parser, Publish-Reihenfolge und die am 2026-12-17 beobachteten
Fallstricke - liegt in **`REVIEW-CHATGPT-HOWTO.md`** im Repo-Wurzelverzeichnis
und ist vor dem Review zu lesen.

Kurzform:
- Der Reviewer liest den Stand **auf GitHub** (Commit, Compare-Diff, Dateien).
  Bindung ueber `IMPLEMENTATION_COMMIT` (letzter Verhaltens-Commit) und
  `FINAL_HEAD` (finaler HEAD der Welle); das Antwortformat ist exakt wie in der
  Howto vorgegeben.
- **Unabhaengigkeit des Reviewers (harte Voraussetzung):** die Review-Konversation
  darf **nicht** die Konversation (bzw. der Agent) sein, die den geprueften Code
  geschrieben hat - das waere eine **Selbstpruefung** und ist **nicht zulaessig**,
  gleichgueltig wie gruendlich sie ausfaellt. Wurde die Implementierung in einer
  ChatGPT-Konversation erstellt (z. B. die Linux-/Alpine-Aenderungen der
  „Linux-Coder“-Session), muss das Review dieser Aenderungen in einer
  **anderen** Konversation laufen, die diesen Code nie geschrieben hat. Bei
  Zweifeln wird die Beziehung im Review-Auftrag ausdruecklich benannt, damit der
  Reviewer das Mandat als Selbstpruefung ablehnen kann.
- Der Reviewer baut, testet, schreibt und mutiert **nichts**; das Review ist
  read-only. Gate-Belege werden ihm als *vorgelegte* Belege genannt, nicht als
  unabhaengig verifiziertes Ergebnis.
- `REJECTED` oder offene Befunde blockieren Merge/Tag/Release/Deploy. Es wird
  **kein** Verdikt erfunden oder "repariert"; der Parser bricht fail-closed ab.
  Der Reviewer wird ausdruecklich gebeten, bei fehlender Evidenz `UNRESOLVED`
  zu schreiben statt `RESOLVED`.
- Ist die Reviewer-Konversation **voll**, deaktiviert ChatGPT den Absendeknopf
  (`ABSENDEKNOPF_DEAKTIVIERT`). Das ist **kein** Codefehler: eine neue Session
  starten. Ebenso: gibt der Relay eine **fremde/stale** Antwort zurueck (die
  Konversation enthaelt bereits eine stabile Antwort), muss das Ergebnis am
  Inhalt geprueft werden (Verdikt-Block vorhanden?) - und nicht blind
  uebernommen werden.
- Merge/Tag/Release/Deploy werden **erst behauptet, wenn sie stattgefunden
  haben**; der Deploy erfolgt ausschliesslich aus dem GitHub-Release-Asset.
