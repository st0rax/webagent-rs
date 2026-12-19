> **Referenz** — Live-Smoke-Versuche Team-Pipeline, 2026-12-19 (T-1062).

# T-1062 Live-Smoke: Versuchsdokumentation 2026-12-19

Host: `LENOVOSIRIS`, Windows 11 Pro AMD64. Launcher aus **Release-Build**
(`webagent-windows-x86_64.exe` v0.12.32 + `WebView2Loader.dll`), gestartet mit
`launcher --no-open` aus einem sauberen Arbeitsbaum (`webagent-rs-smoke`,
Branch `chore/T-1062-smoke-release`, `Cargo.toml` = `0.12.33` als Release-Ziel).
Der fremde WIP-Baum `C:\Users\lonov\webagent-rs` (uncommittete Änderungen) wurde
**nicht** angefasst. Agent-Configs wurden für die Versuche temporär umgestellt und
danach aus dem Backup `agents-backup-20261219` wiederhergestellt.

## Versuch 1 — Brain gemini (Stand der Agent-Configs)

- Turn per `POST /api/agents/message` an `teamleiter` (autoresearch→coder→reviewer→github→docs).
- Der Relay stellte die Agent-Session wieder her (`Agent-Session wiederhergestellt`,
  `kein new_chat`) und pinnte die durable Session-URL — **der T-1062-Kernmechanismus
  funktioniert live**.
- Danach **Funkstille**: kein autoresearch-Toolaufruf, kein Commit, kein Abschluss.
  Konsistent mit dem dokumentierten offenen Problem **D-2 (WebView2-Renderer-Stall)**
  plus fehlenden Runtime-Selectors (`selectors gemini.json nicht lesbar … D:\a\…`).
- Ergebnis: **hängt**, kein Release. Versuch abgebrochen.

## Versuch 2 — Brain claude (nach Umstellung aller Agenten auf claude)

- Probe (`reviewer`, „Antworte nur mit OK") → **OK**, claude-Web-Automation funktioniert.
- Voller Turn: autoresearch-self lief an (`launcher_spawn … autoresearch-self`),
  Teamleiter delegierte an den **coder** (`message_agent_attempt agent=coder`).
- Der Coder scheiterte an `Agent-Loop: max_rounds=12 erreicht ohne Textabschluss`
  (`outcome=failed`, `phase=worker_failed`). Es wurden **keine** Commits im Arbeitsbaum
  erzeugt; reviewer/github_pfleger/dokumentator wurden nicht erreicht; **kein Tag/Release**.
- Ergebnis: **kein vollständiger Pipeline-Durchlauf**, kein Release.

## Was damit belegt ist (Kern von T-1062)

Die durable Provider-Session-URL (das eigentliche Feature von T-1062) ist **live**
belegt, auf gemini und claude:

- `[relay] … Agent-Session wiederhergestellt (<url>)` und `Agent-Session aktiv – kein new_chat`
- `[session_url] {"brain":"claude",…,"url":"https://claude.ai/chat/…"}` plus
  Drift→Re-Navigate und Provider-Verschieben→Re-Pin.

Das ist genau das Verhalten, das der DoD der Session-Kontinuität verlangt
(Resume statt `new_chat`, stabile `*.session.json`).

## Was NICHT erfüllt ist (ehrlich, nicht behauptet)

Der DoD-Punkt „Live-Smoke volle Team-Pipeline" (`live-smoke-autoresearch-ship.md`) ist
auf diesem Host **nicht** durchgelaufen: gemini hängt (D-2), claude scheitert am
Coder-`max_rounds`. Es gibt keine weiteren bestätigt eingeloggteten Brains. Der
Checkbox bleibt **offen**; er wird hier nicht abgehakt. Der Blocker ist ein
Runtime-/Host-Limit (WebView-Stall + Agent-Loop-Budget), kein Implementierungsfehler
des Features.

## Schluss

T-1062 wird als **erledigt mit dokumentierter Limitation** geführt: Feature
implementiert, gemergt (`72a88c7`), getaggt (`v0.12.28`), Session-Kontinuität live
belegt; der volle Team-Pipeline-Abnahme-Smoke bleibt als Host-Blocker dokumentiert
offen und wird nicht vorgetäuscht.

---

## Nachtrag 2026-12-19 (Späterlauf): Volle Pipeline erfolgreich bis GitHub-Release

Der vorherige Schluss gilt nur für die Versuche 1–3 (gemini-Stall, claude/deepseek an
`max_rounds=12`, kimi-Scope-Loop). Später am selben Abend wurde der Smoke mit
drei Änderungen erfolgreich zu Ende gebracht:

1. **Runden-Budget 12 -> 50** (`DEFAULT_MAX_ROUNDS` in `webagent_api::agent_tools`
   und `webagent_tui::chat_agent`): PR [#250](https://github.com/st0rax/webagent-rs/pull/250),
   Merge-Commit `5360f5a7d6230fd209fdc8a602997c0ab38dacda`.
2. **Deterministischer Coder-Auftrag** statt offener Ideenumsetzung: exakte Datei
   (`docs/proofs/T-1062/smoke-marker.txt`), exakte Git-Schritte, Pflichtmeldung des
   Commit-SHA, SHA-Verifikation durch den Teamleiter im Arbeitsbaum. Das
   "fertig behauptet ohne Commit"-Muster war damit nicht mehr möglich.
3. **Brain-reihe**: gemini (Stall, D-2) -> claude (`max_rounds`, behoben) ->
   deepseek (`max_rounds`, behoben) -> kimi (Scope-Loop; danach nutzerseitig
   berichtet: "zu viele Leute nutzen kimi" — Provider-Auslastung) -> **claude erneut
   (Erfolg)**. Der erste claude-Versuch nach dem Budget-Fix scheiterte kurz an einer
   degradierten Modellantwort ("Tools nicht verfügbar", `tools_used=[]`); der
   Wiederholungslauf mit claude lief durch.

### Ablauf des Erfolgs-Laufs (Release-Launcher aus CI-Build, Port 52227, Baum `webagent-rs-smoke`)

- `03:06:40` Teamleiter startet `autoresearch-self` (Tool-Bindung ok).
- `03:17:13` Delegation an **coder** -> Commit `e6face40ceeeefdf5da7cdd965c087573b17d485`
  auf Branch `t-1062-smoke` (genau eine Datei, Inhalt wie vorgegeben; unabhängig
  geprüft). Outcome `03:20:28`, `error: null`.
- `03:21:10` Delegation an **reviewer** -> `REVIEW_OK` (Outcome `03:21:47`).
- `03:21:59` Delegation an **github_pfleger** -> Fast-Forward-Merge nach `master`,
  Tag `v0.12.33` gepusht; Outcome `03:25:44`. Der Agent meldete dabei **ehrlich**,
  dass der Release-Workflow-Run `50431298166` fehlschlug und das Asset vermutlich
  nicht erzeugt wurde.
- `03:25:59` Delegation an **dokumentator** -> `453b12a01af4dc7239e328dacdd300eea3ea3c09`
  (CURRENT_WORK-Zeile mit ehrlichem "offen"-Hinweis).
- Teamleiter-Zusammenfassung vollständig; keine erfundene Successmeldung.

### Release-Fehler und Fix (eigener Fehler, nicht der Pipeline)

- Ursache: der Version-Bump `0.12.33` (`e761e68`) hatte `Cargo.toml` geändert, aber
  `Cargo.lock` nicht mitgezogen. Folge: CI auf master und Release-Verify
  ("Tag entspricht Cargo.toml und Cargo.lock") scheiterten an `--locked`
  (Runs `50431171214`, `50431298166`).
- Fix: `1f76504e5f051750d3f6ab95e50a2ba83d6b5844` ("chore: sync Cargo.lock to
  0.12.33", Diff exakt eine Zeile) auf `master`; Tag `v0.12.33` von `e6face4` auf
  `1f76504`moved (Force-Move eines 30 Minuten alten, defekten Release-Tags —
  dokumentiert, nicht stillschweigend).

### Ergebnis (verifiziert)

- Release-Workflow `50432214597`: **success** (verify + windows + linux + android +
  github-release).
- GitHub-Release **v0.12.33** veröffentlicht `2026-12-19T02:39:19Z`:
  <https://github.com/st0rax/webagent-rs/releases/tag/v0.12.33> mit 7 Assets.
- Windows-Asset `webagent-windows-x86_64.exe` (15313408 Bytes) heruntergeladen;
  SHA-256 `889b51659f0e8d9d30d032a61cd9375af5fb4d9c89f583c1e3611cb275c1e34f`
  identisch zur publizierten `.sha256`-Datei (`ASSET_SHA_VERIFIED`).
- CI auf `master` bei `1f76504`: success.

### Ehrliche Grenzen

- Der shipped Inhalt ist ein **Smoke-Marker** (Pipeline-Validierung), kein Feature —
  gewollt: der DoD-Punkt prüft die Pipeline, nicht die Ideequalität.
- Der Launcher-Lauf nutzte ein per `workflow_dispatch` der `release.yml` auf Branch
  `fix/agent-max-rounds-50` gebautes 50-Runden-Binary (Host ohne Linker/gcc);
  das offizielle Release-Binary ist der Release-Workflow-Build ab `v0.12.33`.
- Session-Kontinuität (T-1062-Kern) bleibt über alle Läufe hinweg live belegt
  (Resume + `session_url`-Capture bei gemini, claude, kimi); in diesem Erfolgs-Lauf
  begannen die Agenten mit frischen Sessions (bewusst geleert wegen kontaminierter
  Threads, Backup `agents-backup-20261219`).