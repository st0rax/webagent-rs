# Unabhängiger Review — Managed-Tool-Prompt-Budget

**Referenz:** Historischer Reviewbeleg; der laufende Stand steht in `docs/CURRENT_WORK.md`.

**Datum:** 2026-12-15
**Modus:** read-only
**Review-Basis:** `95300f68f0a41627cc38377210d2d76d05a18c67`
**Geprüfte Datei:** `crates/webagent-api/src/agent_tools.rs`

## Erstes Verdikt

Der erste unabhängige Review wurde mit **REJECTED** zurückgegeben:

- **High:** Die Originalaufgabe wurde vor der Budgetierung irreversibel auf
  4.000 Zeichen gekürzt.
- **Medium:** Jüngste Beobachtungen waren nicht explizit reserviert; bei
  knappem Budget konnte der Beobachtungsbereich vollständig verschwinden.
- **Medium:** Tests prüften die geforderten Preservation-Eigenschaften und
  exakten Grenzen nicht ausreichend.
- **Low:** Der Fallback erzwingte seine Grenz-Postcondition nicht explizit.

## Überarbeitung

Der Patch wurde daraufhin geändert:

- kein vorzeitiges 4.000-Zeichen-Cap mehr;
- vollständige Originalaufgabe im Task-Abschnitt;
- getrennte Budgets für Originalaufgabe und Beobachtungen;
- Head/Tail-Kappung für beide Abschnitte, sodass der Schwanz der jüngsten
  Beobachtung erhalten bleibt;
- exakte Limit-/Limit+1-Tests;
- Produktions-Toolset-Test mit sieben Schemas;
- Long-Task-, Head-/Tail- und Latest-Observation-Sentinels;
- Tiny-Budget- und Nicht-Gemini-Bytegleichheitstests;
- Fail-closed-Framingpfade und exakt gekappter Tiny-Budget-Helper.

## Re-Review-Ergebnis

- **Blocker:** keine
- **High:** keine
- **Medium:** keine
- **Low:** keine

Der Re-Review bestätigte:

1. Das irreversible Task-Pre-Clip ist entfernt.
2. Task- und Latest-Observation-Erhalt sind getrennt budgetiert und getestet.
3. Boundary-, Produktions-Toolset- und Nicht-Gemini-Abdeckung sind ausreichend.
4. Kein erzeugter Prompt kann den Relay-Guard überschreiten.
5. Das Tool-Schema-Reframe bleibt aktiv.
6. `git diff --check` und `cargo fmt --all -- --check` waren grün.

**VERDICT: APPROVED**
