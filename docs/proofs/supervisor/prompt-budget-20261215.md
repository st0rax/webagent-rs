# Supervisor-Beleg — Managed-Tool-Prompt-Budget

**Referenz:** Historischer Laufzeitbeleg; der laufende Stand steht in `docs/CURRENT_WORK.md`.

**Datum:** 2026-12-15
**Status:** lokal verifiziert; unabhängiger Re-Review freigegeben; nicht in `master` integriert
**Implementierungs-Commit:** `0f3713e2e75a0dd6e2548707c2c471e1201f909a`

## Incident

Der Dogfooding-Versuch `attempt-4-reframed-tools-fresh-sessions` belegte zwei
Dinge zugleich:

1. Der Tool-Reframe-Fix funktionierte. Nach dem Goal-Read wurden die Rollen
   `designer`, `dokumentator` und `github_pfleger` tatsächlich ausgeführt.
2. Ein späterer Continuation-Prompt überschritt Gemini's gemessene
   Composer-Grenze: HTTP `502`, **39.449 gesendete Zeichen bei 24.000
   erlaubten Zeichen**.

Die HTTP-Antwort lieferte deshalb kein finales `delegations`-Array. Die drei
Rollen-Delegationen wurden stattdessen aus der autoritativen
`teamleiter.chat.jsonl`-Delta nachgewiesen; sie werden nicht als abgeschlossener
Gesamtlauf ausgegeben.

## Ursache

Das Relay-Guard zählt den gesamten gesendeten Prompt. Die vorherige Kappung
berücksichtigte nur den Inhalt, nicht das feste Tool-Schema-Framing und
akkumulierte Worker-Ausgaben. Dadurch lag der sichtbare Aufgabentext teils
unter dem Cap, der tatsächlich gesendete Prompt aber darüber.

## Lokale Reparatur

Der bereits upstream committete T-1065-Ansatz aus
`b8c0226521aa1f3fcd0176f552b89f70f23f40a7` wurde **nicht** wholesale aus dem
dirty Kanonik-Worktree kopiert. Auf dem sauberen Infrastruktur-Branch wurde
minimal portiert:

- `frame_within_budget` rechnet Tool-Framing und Inhalt gemeinsam gegen
  `max_prompt_chars_for(brain)`;
- die vollständige Originalaufgabe wird nicht mehr vorab blind auf 4.000
  Zeichen gekürzt;
- Originalaufgabe und Beobachtungen erhalten getrennte Budgets;
- bei Kappung behalten Aufgabe und Beobachtungen Kopf und Ende; damit bleibt
  der jüngste Worker-Output im Schwanz erhalten;
- `truncate_head_tail` überschreitet selbst sehr kleine Budgets nicht;
- jeder Framing-Pfad prüft die Grenze und bricht fail-closed ab, statt einen
  überlangen Prompt weiterzureichen;
- Nicht-Gemini-Brains bleiben unverändert.

Der vorherige Tool-Schema-Reframe aus Commit `2eeb810` bleibt aktiv.

## Verifikation

- `git diff --check`: grün
- `cargo fmt --all -- --check`: grün
- fokussierte `agent_tools`-Tests: **12 passed, 0 failed**
- `cargo +stable-x86_64-pc-windows-gnu test --locked -p webagent-api --lib`:
  **214 passed, 0 failed, 0 ignored**
- `cargo +stable-x86_64-pc-windows-gnu clippy --locked -p webagent-api --all-targets -- -D warnings`: grün
- `cargo +stable-x86_64-pc-windows-gnu build --locked --release -p webagent -j 1`:
  grün, 4m 57s

Die Regressionstests decken vollständige Long-Tasks, getrennte Task-/Observation-
Budgets, jüngste Observation, alle sieben Produktions-Toolschemas, exakte
Limit-/Limit+1-Grenze, Tiny-Budgets und Nicht-Gemini-Bytegleichheit ab.

## Unabhängiger Review

Der erste Review wurde mit **REJECTED** zurückgegeben: Die Aufgabe wurde irreversibel
vorab gekürzt, jüngste Beobachtungen waren nicht explizit reserviert, Tests
deckten die Preservation-Eigenschaften nicht ab und der Fallback erzwingte seine
Postcondition nicht vollständig.

Alle Findings wurden behoben. Der Re-Review fand **keinen Blocker, High,
Medium oder Low Finding**:

**Verdikt:** `VERDICT: APPROVED`

Review-Beleg: [prompt-budget-review-20261215.md](prompt-budget-review-20261215.md).

## Laufzeit-Artefakt

- **EXE:** `C:\Users\lonov\AppData\Local\Temp\opencode\sdlc-dogfooding-run-20261214-211351\runtime-budget\webagent.exe`
- **EXE-SHA-256:** `cdfec447340c1a1b71bd025dfb76c9342ebd68f3b1e79c8d1ac58005839be406`
- **Loader-SHA-256:** `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`
- **Manifest:** `runtime-budget\runtime-manifest.json`
- **Status:** lokale Werkbank-Laufzeit; kein Release, Deployment oder Master-Merge

## Reichweite

- `message_agent`-Aufrufe innerhalb eines Tool-Batches werden vom aktuellen
  Launcher weiterhin sequenziell ausgeführt. Ein Batch ist kein Beleg für
  Gleichzeitigkeit.
- F-2 bleibt offen, bis der SDLC-Lauf es auswählt, implementiert und unabhängig
  belegt.
- Die Ursache des ursprünglichen Panics vom 2026-12-13 bleibt unbekannt.
- Der OpenCode-Supervisor lief mit `MiniMax-M3.1-Flash`, nicht mit dem im
  ursprünglichen Ziel genannten `Mistral Large 4`.
