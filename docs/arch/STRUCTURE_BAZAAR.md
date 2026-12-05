# Phase 18 — Struktur-Bazaar (Code Quality)

> **Referenz / Arbeitsanweisung.** Quelle fuer die freien Tasks T-1031..T-1037.
> Kein Soll-Zustand fuer Laufzeitverhalten. Verhalten bleibt; Struktur wird
> einfacher. Operative Wahrheit: `docs/TASKBOARD.json` + `docs/CURRENT_WORK.md`.

**Stand:** 2026-12-03. Ausloeser: strenge Code-Quality-Review von
`st0rax/webagent-rs` (`master` @ `20e7d16` / v0.12.0) plus Vertiefung Send/Verify.

## 1. Warum dieser Bogen

G-001 (funktionierender Bazaar) und Phase 16/17 (Crates, CLI-Gruppen) sind
erledigt. Die **Innenstruktur** ist trotzdem noch Bazaar-unfreundlich:

- 28 Rust-Dateien >1000 Zeilen; Spitzen `verify.rs` / `webview_runtime.rs` /
  `brain_probe.rs` / `send.rs` >2000 Zeilen.
- CLI-Cleanup T-1027..T-1030 hat die **Hilfe** verkuerzt, `src/cli.rs` aber von
  ~1037 auf ~1510 Zeilen wachsen lassen (Dual-Surface: Nest + flache Aliasse
  ohne shared `*Args` fuer Ask/Run/Relay).
- Attach-Pfad ist selektorgetrieben (`strat_flag`); Text-Send hat noch drei
  Pipelines (`send_generic` / `send_gemini` / `send_qwen`) mit **Drift**
  (Preflight, `user_baseline`, Submit-Flags nur im Generic).

Phase 18 macht daraus **claimbare Scheiben**, nicht einen Mega-Refactor-Branch.

## 2. Bazaar-Regeln fuer diesen Bogen (zusaetzlich zum WORK_CONTRACT)

1. **Ein Task, ein Branch, ein Scope.** Kein „gleich noch schnell verify mit“.
2. **Verhalten unveraendert**, solange der Task nicht explizit Bugfix heisst.
   Gates: bestehende Tests gruen; neue Tests fuer extrahierte reine Logik.
3. **Komplexitaet loeschen, nicht verschieben.** Ziel ist weniger Konzepte
   (weniger Forks, weniger Feld-Duplikate), nicht nur neue Ordner.
4. **Attach-Muster ist Vorbild** fuer Send: JSON-Semantik (`submit_mode`,
   `preflight`, …), kein `send_strategy: ["gemini"]` das auf Rust-Symbole zeigt.
5. **Dateigroesse:** eine Produktionsdatei soll durch den Task nicht weiter ueber
   1000 Zeilen wachsen. Ideal: unter die Grenze oder klar in Module splitten.
6. **Restschuld aus Phase 17** (`run`-Gruppe, Diagnose-JSON, tui/benchmark unter
   `dev`) bleibt claimbar — parallel zu Struktur-Tasks, solange `depends_on`
   erfuellt ist.
7. **Kein Semver/Tag/Release** noetig fuer reine Struktur-Scheiben; Spielewiese-
   Deploy nur nach gruener CI und Owner-Absprache.

## 3. Befunde → Tasks (Landkarte)

| Befund | Task | Art |
|---|---|---|
| Board + Anweisung oeffnen | T-1031 | docs (dieser Schnitt) |
| Ask/Run/Relay Feld-Duplikate; `cli.rs` >1k | T-1032 | refactor |
| Phase-17 Restschuld: Diagnose-JSON haerten | T-1033 | code (last free) |
| Drei Send-Pipelines + Drift | T-1034 | refactor done |
| `send.rs` Monolith (attach/submit/diag) | T-1035 | refactor → `send/` done |
| `verify.rs` God-Modul + doppeltes Proof/Wait | T-1036 | refactor → `verify/` done |
| Phase-17 Restschuld: tui/benchmark unter `dev` | T-1037 | code done |

Abhaengigkeiten: T-1035 und T-1036 bauen auf T-1034 (erst Pipeline
vereinheitlichen, dann zerlegen). T-1032/T-1033/T-1037 sind unabhaengig von
Send/Verify und koennen parallel gelaufen werden.

## 4. Explizit Out of Scope (Phase 18)

- Fernbetrieb / Monitoring (weiter No-Go laut `PRODUCTION_READINESS.md`).
- Neue Provider-Features, Play-Mode T-978..T-996, Chat-Tool-Loop-Live.
- Root-Crate in weitere Business-Crates splitten (braucht eigenen Design-Task).
- Layer-Exceptions massenhaft loeschen ohne eigenen Claim.
- Hard-Remove von CLI-Alias-Namen.

## 5. Abnahme-Hinweis fuer Reviewer

Bei Struktur-PRs zusaetzlich zur normalen Checkliste pruefen:

- Sind Provider-Forks wirklich weg bzw. nur noch Datenprofile?
- Ist die Dual-CLI-Flaeche duenner geworden (shared Args), nicht nur `hide`?
- Bleibt `ensure-bridge.ps1` / `api serve` Aufruf kompatibel?
- Wurde eine Datei ohne Zerlegung weiter aufgeblasen?

## 6. Verwandte Dokumente

- `docs/WORK_CONTRACT.md` — Claim/DoD/Inspektor
- `docs/arch/CLI_GROUPS.md` — CLI-Gruppen-Ist und Restschuld
- `docs/arch/CRATE_SPLIT.md` / `LAYERS.md` — Crate- und Layer-Ratchet
- `docs/arch/layer_exceptions.txt` — grandfathered graph debt
