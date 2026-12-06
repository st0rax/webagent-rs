# Phase 20 — Root-Crate Extraktion (nach T-1044)

> **Referenz / Arbeitsanweisung.** Quelle fuer die freien Tasks T-1046..T-1049.
> Kein Soll-Zustand fuer Laufzeitverhalten. Verhalten bleibt; Workspace wird
> schaerfer geschnitten. Operative Wahrheit: `docs/TASKBOARD.json` +
> `docs/CURRENT_WORK.md`. Design-Grundlage: `docs/arch/CRATE_SPLIT.md` §10.

**Stand:** 2026-12-06. Ausloeser: Phase 19 (T-1038..T-1045) abgeschlossen auf
`master` @ `60fdeb6`; Folgeskizzen F1–F3 aus T-1044 werden claimbar.

## 0. Phase 19 — abgeschlossen

Phase 19 hat God-File-Modul-Splits und zwei Design-Slots erledigt:

| Task | Ergebnis |
|---|---|
| T-1038 | Board + STRUCTURE_BAZAAR (P19) |
| T-1039..T-1043 | webview_runtime / brain_probe / controller / benchmark-pipeline / run_store Module |
| T-1044 | Root-Crate Design (`CRATE_SPLIT.md` §10) |
| T-1045 | CLI `run`-Gruppe Entscheidung (`CLI_GROUPS.md` §9; Nest deferred) |

## 1. Warum Phase 20

God-Files sind in Module zerlegt; der **naechste Hotspot** ist der Root als
Business-Monolith. T-1044 priorisiert:

1. Benchmark↔Controller-Cycle / Fassade (Blocker vor Extraktion)
2. Crate `webagent-benchmark`
3. Crate `webagent-controller`

Optional spaeter (nicht in diesem Board-Schnitt): `webagent-webui` /
`webagent-tui` (F4), CLI-`jobs`-Nest (F-jobs aus T-1045).

## 2. Bazaar-Regeln (zusaetzlich zum WORK_CONTRACT)

1. **Ein Task, ein Branch, ein Scope.** Kein „gleich noch schnell TUI mit“.
2. **Verhalten unveraendert**, solange der Task nicht explizit Bugfix heisst.
   Gates: bestehende Tests gruen; neue Tests nur fuer extrahierte reine Logik /
   Trait-Grenzen.
3. **Komplexitaet loeschen, nicht verschieben.** Cycle zuerst messen und
   schrumpfen; dann Move.
4. **Dateigroesse:** eine Produktionsdatei soll durch den Task nicht weiter ueber
   1000 Zeilen wachsen.
5. **Ein Contributor = ein Claim**; parallele Claims nur bei disjunkten Scopes
   und erfuelltem `depends_on`.
6. **Kein Semver/Tag/Release** fuer reine Struktur-Scheiben; Spielewiese-Deploy
   nur nach gruener CI und Owner-Absprache.
7. **Owner-Gate fuer Workspace-Member:** dieses Board oeffnet die Claims; jeder
   Move-PR bleibt inkrementell (ein Crate pro PR) und behält Root-Reexports.

## 3. Befunde → Tasks (Landkarte)

| Befund | Task | Art |
|---|---|---|
| Board + Anweisung oeffnen | T-1046 | docs (dieser Schnitt) |
| Benchmark↔Controller Fassade / Cycle | T-1047 | refactor (F1) |
| Workspace-Member `webagent-benchmark` | T-1048 | refactor (F2) |
| Workspace-Member `webagent-controller` | T-1049 | refactor (F3) |

Abhaengigkeiten: T-1047..T-1049 haengen an T-1046. T-1048 und T-1049 haengen
an T-1047 (Fassade zuerst). T-1049 haengt zusaetzlich an T-1048 (Benchmark
zuerst laut §10.4), damit der Cycle nicht im falschen Crate landet.

## 4. Explizit Out of Scope (Phase 20)

- Fernbetrieb / Monitoring (weiter No-Go laut `PRODUCTION_READINESS.md`).
- F4 (`webagent-webui` / `webagent-tui`) und F-jobs (`CLI_GROUPS.md` §9) —
  nicht vorclaimen.
- Layer-Exception-Massenlöschen ohne eigenen Claim.
- Hard-Remove von CLI-Alias-Namen.
- Semver/Tag/Release/Deploy als Teil der Struktur-PRs.

## 5. Abnahme-Hinweis fuer Reviewer

Bei Struktur-PRs zusaetzlich zur normalen Checkliste pruefen:

- Bleibt oeffentliche API / Trait-Oberflaeche verhaltenstreu (Root-Reexports)?
- Sind Tests mitgezogen, nicht stillschweigend geloescht?
- Cycle/Exception nur geschrumpft oder begruendet gleich, nie still wachsen?
- Bleibt `ensure-bridge.ps1` / `api serve` Aufruf kompatibel?
- Ein neues Workspace-Member pro Move-PR; `Cargo.lock` konsistent?

## 6. Verwandte Dokumente

- `docs/WORK_CONTRACT.md` — Claim/DoD/Inspektor
- `docs/arch/CRATE_SPLIT.md` §10 — Design-Grundlage
- `docs/arch/CLI_GROUPS.md` §9 — run/jobs deferred
- `docs/arch/LAYERS.md` / `layer_exceptions.txt` — Ratchet
