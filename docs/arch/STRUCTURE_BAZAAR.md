# Phase 19 — Struktur-Bazaar (God-File Restschuld)

> **Referenz / Arbeitsanweisung.** Quelle fuer die freien Tasks T-1038..T-1045.
> Kein Soll-Zustand fuer Laufzeitverhalten. Verhalten bleibt; Struktur wird
> einfacher. Operative Wahrheit: `docs/TASKBOARD.json` + `docs/CURRENT_WORK.md`.

**Stand:** 2026-12-06. Ausloeser: Phase 18 (T-1031..T-1037) abgeschlossen auf
`master` @ `540aeac`; Restschuld aus dem Code-Quality-Review bleibt in den
grossen Produktionsdateien.

## 0. Phase 18 — abgeschlossen

Phase 18 hat Send/Verify/CLI-Dual-Surface und Phase-17-Restschuld (Diagnose-JSON,
tui/benchmark unter `dev`) als claimbare Scheiben erledigt. Kurz:

| Task | Ergebnis |
|---|---|
| T-1031 | Board + diese Anweisung (P18) |
| T-1032 | Shared Ask/Run/Relay Args + `src/cli/` |
| T-1033 | Diagnose/Doctor JSON-Envelope |
| T-1034 | Eine Send-Pipeline (kein gemini/qwen-Fork) |
| T-1035 | `browser/send/{attach,submit,diagnostics}` |
| T-1036 | `browser/verify/*` + `submission_proof` |
| T-1037 | `tui`/`benchmark` unter `DevCommands` |

## 1. Warum Phase 19

Send/Verify und CLI-Hilfe sind duenner; die **naechsten God-Files** sind noch
Bazaar-unfreundlich (Messung 2026-12-06, Zeilen inkl. Tests):

| Datei | ~LOC | Crate |
|---|---:|---|
| `webview_runtime.rs` | ~2260 | webagent-transport |
| `brain_probe.rs` | ~2190 | webagent-transport |
| `run_store/` (nach T-1043) | max Modul ~969 (`store`) | webagent-core |
| `benchmark/pipeline/` (nach T-1042) | max Modul ~1543 (`run`) | root (`webagent`) |
| `controller/` (nach T-1041) | max Modul ~666 | root (`webagent`) |

Zusaetzlich: Root-Crate-Split Design = **T-1044** (`docs/arch/CRATE_SPLIT.md`
§10). CLI-`run`-Gruppe / Leaf-Konflikt = **T-1045** (`docs/arch/CLI_GROUPS.md`
§9): kein Parent namens `run`; optional spaeter Gruppe `jobs`; Status quo
ohne Nest ist akzeptiert; Implementierung deferred.

## 2. Bazaar-Regeln (zusaetzlich zum WORK_CONTRACT)

1. **Ein Task, ein Branch, ein Scope.** Kein „gleich noch schnell controller mit“.
2. **Verhalten unveraendert**, solange der Task nicht explizit Bugfix heisst.
   Gates: bestehende Tests gruen; neue Tests nur fuer extrahierte reine Logik.
3. **Komplexitaet loeschen, nicht verschieben.** Ziel: klarere Module und weniger
   God-Datei, nicht nur Ordner ohne Schnitt.
4. **Dateigroesse:** eine Produktionsdatei soll durch den Task nicht weiter ueber
   1000 Zeilen wachsen. Ideal: Kern unter ~1000 oder klar in Geschwistermodule.
5. **Parallele Claims ok zwischen disjunkten Dateien** (verschiedene Hotspots),
   aber **ein Contributor = ein Claim**; kein zweiter Hotspot im selben Worktree.
6. **Kein Semver/Tag/Release** fuer reine Struktur-Scheiben; Spielewiese-Deploy
   nur nach gruener CI und Owner-Absprache.

## 3. Befunde → Tasks (Landkarte)

| Befund | Task | Art |
|---|---|---|
| Board + Anweisung oeffnen | T-1038 | docs (dieser Schnitt) |
| `webview_runtime.rs` Monolith | T-1039 | refactor |
| `brain_probe.rs` Monolith | T-1040 | refactor |
| `controller.rs` weiter zerlegen | T-1041 | refactor |
| `benchmark/pipeline.rs` Monolith | T-1042 | refactor |
| `run_store.rs` Monolith | T-1043 | refactor |
| Root-Crate weitere Business-Crates | T-1044 | docs (Design) |
| CLI `run`-Gruppe / Leaf-Konflikt | T-1045 | docs (Design; Entscheidung: kein `run`-Parent, optional `jobs`, Nest deferred) |

Abhaengigkeiten: T-1039..T-1045 haengen an T-1038. Die fuenf Refactors sind
untereinander unabhaengig (disjunkte Dateien/Crates) und koennen parallel von
verschiedenen Contributors gelaufen werden. Design-Tasks T-1044/T-1045 erzeugen
ggf. Folgetasks — nicht in diesem Schnitt vorclaimen.

## 4. Explizit Out of Scope (Phase 19)

- Fernbetrieb / Monitoring (weiter No-Go laut `PRODUCTION_READINESS.md`).
- Neue Provider-Features, Play-Mode T-978..T-996, Chat-Tool-Loop-Live.
- Massenhaftes Loeschen von `layer_exceptions.txt` ohne eigenen Claim.
- Hard-Remove von CLI-Alias-Namen.
- Implementierung des Root-Crate-Splits oder der `run`-Gruppe **vor** dem
  jeweiligen Design-Task (T-1044 / T-1045).

## 5. Abnahme-Hinweis fuer Reviewer

Bei Struktur-PRs zusaetzlich zur normalen Checkliste pruefen:

- Bleibt oeffentliche API / Trait-Oberflaeche verhaltenstreu (nur `pub(crate)`-
  Sichtbarkeit wo noetig)?
- Sind Tests mitgezogen, nicht stillschweigend geloescht?
- Zeilen vorher/nachher im Proof; Produktionsdatei nicht weiter aufgeblasen?
- Bleibt `ensure-bridge.ps1` / `api serve` Aufruf kompatibel (falls CLI/Root)?

## 6. Verwandte Dokumente

- `docs/WORK_CONTRACT.md` — Claim/DoD/Inspektor
- `docs/arch/CLI_GROUPS.md` — CLI-Gruppen-Ist und Restschuld
- `docs/arch/CRATE_SPLIT.md` / `LAYERS.md` — Crate- und Layer-Ratchet
- `docs/arch/layer_exceptions.txt` — grandfathered graph debt
