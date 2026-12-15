# Supervisor-Beleg — Managed-Tool-Reframe

**Referenz:** Historischer Laufzeitbeleg; der laufende Stand steht in `docs/CURRENT_WORK.md`.

**Datum:** 2026-12-14
**Status:** lokal verifiziert; unabhängiger Read-only-Review freigegeben; nicht in `master` integriert
**Zweck:** Laufzeit-Infrastruktur für den vollständigen `teamleiter`-Dogfooding-Lauf

## Incident

Der dritte vorbereitete Dogfooding-Versuch (`attempt-3-direct-script-fresh-sessions`)
antwortete mit HTTP `200`, führte den direkten Goal-Read erfolgreich aus, endete
aber nach dieser ersten Runde ohne Delegation. Die Antwort behauptete, lokale
Werkzeuge und `message_agent` seien nicht verfügbar.

Die erhaltenen Belege zeigen:

- `tools_used = ["bash"]`, `delegations = []`;
- der direkte Goal-Reader lief erfolgreich und bestätigte den erwarteten
  SHA-256 `aa76ad81321659c938bfddde2f8b4cb36482dda03a97883eea3513c632cf8d64`;
- der Launcher sendete nach der Tool-Runde einen Folge-Prompt, der **nicht** mit
  `frame_prompt_with_tools` gerahmt war.

Ursache: `run_managed_tool_turn_with_session` rahmt nur den ersten Prompt mit
den Tool-Schemata. Nach Tool-Ergebnissen wurde bislang nur der rohe
Folge-Text gesendet. Damit verloren `message_agent`,
`start_autoresearch_self` und `autoresearch_history` ihre Schemas nach der
ersten Runde.

## Lokale Reparatur

Der bereits upstream committete, minimale Ansatz aus `37520469bd1fb07e9f966f10e8ae762db1b5d15c`
wurde auf den verifizierten Panic-Fix-Stand `18fcfffe62bc978575973c04a95f3114fbca2324`
backportiert und lokal testbar gemacht:

- `crates/webagent-api/src/agent_tools.rs`
  - `continued_prompt(...)` baut den Folge-Prompt aus Tool-Ergebnissen und dem
    gekürzten ursprünglichen Auftrag;
  - die Fortsetzung wird mit denselben Tool-Schemata und derselben
    `BrowserToolChoice::Auto` neu gerahmt;
  - `continued_prompt_reframes_tool_schemas` prüft Originalauftrag,
    Tool-Ergebnis, Tool-Framing und das `message_agent`-Schema.

Die Änderung liegt in einem eigenen lokalen Worktree/Branch
`fix/managed-tool-reframe-runtime`. Der dirty Kanonik-Worktree
`C:\Users\lonov\webagent-rs` wurde nicht verändert. Insbesondere wurde der
overlappende, uncommitted T-1065-Budget-Patch dort nicht kopiert oder
überschrieben.

## Verifikation

- `git diff --check`: grün
- `cargo fmt --all -- --check`: grün
- fokussierter Regressionstest: grün
- `cargo +stable-x86_64-pc-windows-gnu test --locked -p webagent-api --lib`: grün
- `cargo +stable-x86_64-pc-windows-gnu clippy --locked -p webagent-api --all-targets -- -D warnings`: grün
- Release-Build `cargo +stable-x86_64-pc-windows-gnu build --locked --release -p webagent -j 1`: grün

Die exakten Toolchain-Umgebungsdaten und Hashes werden im separaten
`runtime-manifest.json` des hashgeprüften Laufzeit-Artefakts festgehalten.

## Unabhängiger Review

Ein separater Read-only-Reviewer prüfte ausschließlich
`crates/webagent-api/src/agent_tools.rs` gegen den Basis-Commit
`18fcfffe62bc978575973c04a95f3114fbca2324`:

- Blocker: keine
- High: keine
- Medium: keine
- Low: keine
- Testbewertung: Der fokussierte Test schlägt gegen den alten
  Continuation-Aufbau fehl und schützt damit die gemeldete Regression.
- Grenze: Der Reviewer konnte in seiner Umgebung wegen fehlendem MSVC-`link.exe`
  den Test nicht ausführen; der ausführende GNU-Testlauf oben ist grün.
- Kollisionshinweis: Der Patch darf nicht wholesale in den dirty
  Kanonik-Worktree übernommen werden; dort existiert bereits ein überlappender
  T-1065-Budget-Patch.

**Verdikt:** `VERDICT: APPROVED`

## Folgeprüfung in Versuch 4

Der vierte vorbereitete Dogfooding-Versuch
(`attempt-4-reframed-tools-fresh-sessions`) bestätigte diesen Fix operativ:
Nach dem Goal-Read wurden tatsächlich `designer`, `dokumentator` und
`github_pfleger` delegiert. Der Lauf endete danach mit HTTP `502`, weil ein
späterer Continuation-Prompt **39.449 Zeichen** enthielt, während Gemini's
gemessene Composer-Grenze **24.000 Zeichen** beträgt.

Damit ist der Tool-Schema-Verlust als Ursache des Versuchs 4 ausgeschlossen.
Der neue Blocker war die Prompt-Budgetierung des **kompletten** gesendeten
Prompts inklusive Tool-Framing und akkumulierter Worker-Ausgaben. Er wurde
minimal in Commit `0f3713e2e75a0dd6e2548707c2c471e1201f909a` portiert und
unabhängig mit `VERDICT: APPROVED` geprüft; siehe
[prompt-budget-20261215.md](prompt-budget-20261215.md).

## Reichweite und offene Punkte

- Diese Reparatur ist eine lokale Laufzeit-Infrastruktur und **kein** Product-
  Ship in `master`.
- `message_agent`-Aufrufe werden im aktuellen Launcher innerhalb eines
  Tool-Batches weiterhin sequenziell ausgeführt. Ein Batch ist deshalb kein
  Beleg für echte Gleichzeitigkeit; dies muss der SDLC-Lauf wahrheitsgemäß
  ausweisen.
- F-2 (Launcher liest segmentierte HTTP-Bodies anhand `Content-Length` nicht
  vollständig) bleibt offen, bis dieser Lauf ihn auswählt, implementiert und
  unabhängig belegt.
- Die Ursache des ursprünglichen Panics vom 2026-12-13 bleibt unbekannt.
- Der OpenCode-Supervisor lief mit `MiniMax-M3.1-Flash`, nicht mit dem im
  ursprünglichen Ziel genannten `Mistral Large 4`.
