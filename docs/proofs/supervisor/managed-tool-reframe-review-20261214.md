# Unabhängiger Review — Managed-Tool-Reframe

**Referenz:** Historischer Reviewbeleg; der laufende Stand steht in `docs/CURRENT_WORK.md`.

**Datum:** 2026-12-14
**Modus:** read-only
**Review-Basis:** `HEAD 18fcfffe62bc978575973c04a95f3114fbca2324`
**Geprüfte Datei:** `crates/webagent-api/src/agent_tools.rs`

## Findings

- **Blocker:** keine.
- **High:** keine.
- **Medium:** keine.
- **Low:** keine.

Der Reviewer fand keinen Korrektheits- oder Regressionbefund im geprüften
Patch.

## Begründung

- `continued_prompt(...)` kombiniert Tool-Ergebnisse, den gekürzten
  ursprünglichen Auftrag und `frame_prompt_with_tools(...)`.
- Der Produktionsloop ruft den Helper nach jeder Runde mit Tool-Aufrufen auf;
  damit erhalten alle Folge-Runden dieselben Tool-Schemata und Framing-
  Anweisungen wie die erste Runde.
- Das im Parsing verwendete `tools`-Slice wird unverändert an das Framing
  weitergereicht; kein Custom- oder Managed-Tool wird versehentlich entfernt.
- Parse- und Continuation-Semantik verwenden konsistent
  `BrowserToolChoice::Auto`. Ein normaler finaler Text bleibt möglich, während
  die verfügbaren Tools wieder im Prompt sichtbar sind.
- Der fokussierte Test prüft Originalauftrag, Tool-Ergebnis,
  `[Client-Werkzeuge]` und das serialisierte `message_agent`-Schema. Er würde
  gegen den alten Continuation-Aufbau fehlschlagen.

## Verifikationsgrenze

Der Reviewer konnte `cargo test -p webagent-api
continued_prompt_reframes_tool_schemas` in seiner Umgebung wegen fehlendem
MSVC-`link.exe` nicht ausführen. Das war eine Toolchain-Grenze des Review-
Umfelds, kein Testfehler. `rustfmt --check` und `git diff --check` waren dort
grün; der ausführende GNU-Toolchain-Test des Supervisors war grün.

## Kollisionshinweis

Der dirty Kanonik-Worktree `C:\Users\lonov\webagent-rs` enthält in derselben
Datei bereits einen überlappenden, uncommitted T-1065-Budget-Patch. Der
Review-Patch darf dort nicht wholesale angewendet werden; eine spätere
Portierung muss an `frame_within_budget` und die dortige `next_choice`-Logik
angepasst werden.

**VERDICT: APPROVED**
