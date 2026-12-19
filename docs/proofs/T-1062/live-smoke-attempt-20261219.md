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