> **Archiv.** Kein Soll-Zustand. Aktuell: docs/OVERVIEW.md, TUI-Betrieb: AGENTS.md §6.

# /autoresearch.self — Swarm-Selbstbewertung (Spec)

> **STATUS: UMGESETZT (Banner korrigiert 2026-08-10).** `src/self_research.rs`
> (54 KB), CLI `webagent autoresearch-self` (`src/cli.rs:534`). Der Text unten
> ist die Spezifikation vom 2026-07-21 und beschreibt die Absicht — bei
> Abweichung gilt der Code.
>
> Ursprünglicher Banner: „SPEZIFIZIERT 2026-07-21, Umsetzung delegiert". Verwandt, aber NICHT
> identisch mit dem metrik-getriebenen `autoresearch` (Modify/Verify/Keep/
> Discard). Dies ist eine **Prioritätsfindung durch den Schwarm**: N Vorschläge
> je Brain einsammeln, konsolidieren, abstimmen, gerankte Top-K ausgeben.
> Muster manuell erprobt (2026-07-20/21, Wiki [[verbesserungs-top10-2026-07]]).

## 1. Zweck

Ein Befehl, der das Projekt vom eigenen Brain-Pool bewerten lässt: "Was sind
die wichtigsten nächsten Verbesserungen?" — reproduzierbar, ohne Handarbeit.

## 2. Ablauf (4 Phasen)

1. **Sammeln:** Jedes verfügbare Brain bekommt Projektfakten + "gib GENAU N
   konkrete Verbesserungsvorschläge, nummerierte Liste". Isolierte Profile wie
   beim Swarm (`prepare_swarm_profile`). Blockierte/fehlgeschlagene Brains
   werden übersprungen (flaggen, nicht abbrechen — external-blocks-Regel).
2. **Konsolidieren:** alle ~N·M Vorschläge poolen; EIN Orchestrator-Brain
   (Reliability-Auswahl wie im Swarm, `brain_score`) dedupliziert/clustert sie
   zu einem nummerierten Katalog distinkter Vorschläge (Prompt: "fasse
   Duplikate zusammen, geib eine nummerierte Liste distinkter Vorschläge").
   **Fallback:** schlägt die Konsolidierung fehl → roher gepoolter Katalog
   (dedupe per exaktem Zeilenvergleich), damit die Runde nie ganz scheitert.
3. **Abstimmen (ggf. mehrfach):** der Katalog geht an jedes Brain: "wähle die K
   wichtigsten, nur Nummern, absteigende Priorität". Antworten geparst
   (Ziffern, 1..=Kat.). **Konsens:** ≥2/3 der gültigen Stimmzettel denselben
   Platz 1 (bei &lt;3 Wählern: Einstimmigkeit). Sonst erneute Runde mit
   Zwischenstand, bis Konsens oder `--consensus-rounds` (Default 3).
4. **Auszählen:** gewichtete Borda-Zählung (Platz 1 = K Punkte … Platz K = 1),
   plus Zustimmungshäufigkeit als Tiebreaker. Ausgabe: gerankte Top-K mit
   Punkten und Stimmen; Report-Felder `consensus_reached`, `vote_rounds`,
   `top1_share`.
5. **Optional umsetzen:** mit `--implement` wird Top-1 als Goal in den
   bestehenden `autoresearch`-Modify/Verify-Loop gespeist (Default-Eval
   `cargo test -p webagent-core --lib`, Wiki-Abschnitt „Umsetzung").

## 3. Oberfläche

- **REPL:** `/autoresearch.self [N] [--top K] [--rounds R] [--implement]` —
  Pool, Default N=10, K=10, R=3.
- **CLI:** `webagent autoresearch-self [--suggestions N] [--top K]
  [--consensus-rounds R] [--implement] [--eval …] [--max-iterations N]
  [--brain ID] [--headless] [--facts <datei>]`.
- **Ergebnis** wird zusätzlich als Wiki-Seite `self-research-<stamp>` unter
  data/memory/wiki/ abgelegt (Dogfooding der Wiki-Memory).

## 4. Projektfakten (Phase-1-Kontext)

Da Brains keine URLs laden: die Fakten kommen aus dem Repo selbst, gebündelt
und auf ~1200 Zeichen begrenzt: erste Zeilen von README.md + neuester
PROGRESS.md-Abschnitt + Modulliste (`src/*.rs` mit Zeilenzahl). Optional per
`--facts <datei>` überschreibbar. So bewertet der Schwarm den AKTUELLEN Stand.

## 5. Modul & Wiederverwendung

- Neues Modul `src/self_research.rs` (Kernlogik + reine, testbare Helfer:
  `parse_vote_line(&str, catalog_len) -> Vec<usize>`, `tally(votes, k) ->
  Vec<(usize, u32, u32)>`, `dedupe_pool(lines) -> Vec<String>`,
  `build_facts(...) -> String`).
- Der Browser-Teil (per-Brain-Relay in isoliertem Profil, Orchestrator-Auswahl)
  wird aus `repl.rs::ReplSession::swarm_query` / `run_swarm` wiederverwendet —
  nicht duplizieren; ggf. gemeinsame Helfer extrahieren.

## 6. Tests

Reine Funktionen voll unit-getestet: parse_vote_line (Ziffern, Duplikate,
Out-of-Range, Prosa drumherum, leere Antwort), tally (Borda + Tiebreaker,
Gleichstand), dedupe_pool (exakte Duplikate, Whitespace/Case-Normalisierung).
Kein Live-Brain im Test (der Orchestrator prüft e2e).

## 7. Außerhalb dieses Schnitts

- Semantische statt exakter Dedup in Phase 2 ohne LLM (später).
- Mehrere Top-K sequentiell umsetzen (nur Top-1 via `--implement`).
- Multi-Account-Deploy / Dogfood-Aufseher als automatischer Trigger.
