# Phase 21 — UI-Crate Extraktion (nach F4 / T-1044)

> **Referenz / Arbeitsanweisung (historisch).** Tasks T-1050..T-1052 sind
> laut `docs/TASKBOARD.json` **done** (PRs #163/#165/#167). Diese Datei bleibt
> als Anweisungs-/Design-Log; keine neuen Claims hierauf. Operative Wahrheit:
> `docs/TASKBOARD.json` + `docs/CURRENT_WORK.md`. Design-Grundlage:
> `docs/arch/CRATE_SPLIT.md` §10.

**Stand:** 2026-12-06 (Board-Öffnung); **Abschluss bestätigt Hygiene 2026-12-12**.
Ausloeser damals: Phase 20 (T-1046..T-1049) abgeschlossen auf `master` @
`800e0e7`; Folgeskizze F4 aus T-1044 wurde claimbar (WebUI, dann TUI).

## 0. Phase 20 — abgeschlossen

Phase 20 hat die Root-Crate-Extraktion F1–F3 erledigt:

| Task | Ergebnis |
|---|---|
| T-1046 | Board + STRUCTURE_BAZAAR (P20) |
| T-1047 | Benchmark↔Controller-Fassade / Cycle schrumpfen |
| T-1048 | Workspace-Member `webagent-benchmark` |
| T-1049 | Workspace-Member `webagent-controller` |

## 1. Warum Phase 21

Nach Benchmark- und Controller-Extraktion bleiben die **UI-Schalen** im Root
der naechste klare Hotspot laut T-1044 / §10.2–10.4:

1. Crate `webagent-webui` (mittel — HTTP/UI-Grenze)
2. Crate `webagent-tui` (niedrig — Feature-Hygiene hinter `tui`)

Optional spaeter (nicht in diesem Board-Schnitt): CLI-`jobs`-Nest (F-jobs aus
T-1045 / `CLI_GROUPS.md` §9).

## 2. Bazaar-Regeln (zusaetzlich zum WORK_CONTRACT)

1. **Ein Task, ein Branch, ein Scope.** Kein „gleich noch schnell TUI mit“.
2. **Verhalten unveraendert**, solange der Task nicht explizit Bugfix heisst.
   Gates: bestehende Tests gruen; neue Tests nur fuer extrahierte reine Logik.
3. **Komplexitaet loeschen, nicht verschieben.** Feature-Grenzen (`tui`, WebUI)
   klar kapseln; Root-Reexports behalten.
4. **Dateigroesse:** eine Produktionsdatei soll durch den Task nicht weiter ueber
   1000 Zeilen wachsen.
5. **Ein Contributor = ein Claim**; parallele Claims nur bei disjunkten Scopes
   und erfuelltem `depends_on`.
6. **Kein Semver/Tag/Release** fuer reine Struktur-Scheiben; Spielewiese-Deploy
   nur nach gruener CI und Owner-Absprache.
7. **Owner-Gate fuer Workspace-Member:** dieses Board oeffnet die Claims; jeder
   Move-PR bleibt inkrementell (ein Crate pro PR) und behält Root-Reexports.
8. **Bevorzugte Reihenfolge:** `webagent-webui` (T-1051) vor `webagent-tui`
   (T-1052), sofern beide free sind — Produktfokus HTTP/UI vor Legacy-TUI.

## 3. Befunde → Tasks (Landkarte)

| Befund | Task | Art |
|---|---|---|
| Board + Anweisung oeffnen | T-1050 | docs (dieser Schnitt) |
| Workspace-Member `webagent-webui` (+ UI-gekoppelte `group_run`/`fakebrain`) | T-1051 | refactor (F4a) |
| Workspace-Member `webagent-tui` (+ `repl`/`welcome`/`canary`/`autoresearch`; Phase-B via Hook) | T-1052 | refactor (F4b) |

Abhaengigkeiten: T-1051 und T-1052 haengen an T-1050. Keine harte Kante
zwischen T-1051 und T-1052 (unabhaengige Crates); bei freier Wahl zuerst
WebUI claimen.

## 4. Explizit Out of Scope (Phase 21)

- Fernbetrieb / Monitoring (weiter No-Go laut `PRODUCTION_READINESS.md`).
- F-jobs (`CLI_GROUPS.md` §9) — nicht vorclaimen.
- Erneutes Verschieben von core/transport/api/benchmark/controller.
- Layer-Exception-Massenlöschen ohne eigenen Claim.
- Hard-Remove von CLI-Alias-Namen.
- Semver/Tag/Release/Deploy als Teil der Struktur-PRs.

## 5. Abnahme-Hinweis fuer Reviewer

Bei Struktur-PRs zusaetzlich zur normalen Checkliste pruefen:

- Bleibt oeffentliche API / Trait-Oberflaeche verhaltenstreu (Root-Reexports)?
- Sind Tests mitgezogen, nicht stillschweigend geloescht?
- Bleibt Feature-Flag-Verhalten (`tui`, WebUI-Pfade) kompatibel?
- Bleibt `ensure-bridge.ps1` / `api serve` Aufruf kompatibel?
- Ein neues Workspace-Member pro Move-PR; `Cargo.lock` konsistent?
- TUI: `panel_sink` / `brain_grid` Desktop-Sink im Root oder Stub belassen
  (wie T-1007 / CRATE_SPLIT §10.3)?

## 6. Verwandte Dokumente

- `docs/WORK_CONTRACT.md` — Claim/DoD/Inspektor
- `docs/arch/CRATE_SPLIT.md` §10 — Design-Grundlage
- `docs/arch/CLI_GROUPS.md` §9 — run/jobs deferred
- `docs/arch/LAYERS.md` / `layer_exceptions.txt` — Ratchet
