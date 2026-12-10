# Rollen — Implementer und Reviewer

> **Referenz.** Verbindliche Rollentrennung fuer Agenten-Arbeit; Details in
> `AGENTS.md` (Projektregeln) und `docs/WORK_CONTRACT.md`.

## Implementer
- Baut Features/Fixes auf einem eigenen Branch.
- Committet kleine Scheiben, pusht regelmäßig.
- Hinterlässt einen **Handoff** (in CURRENT_WORK oder als PR-Beschreibung):
  Basis-Commit, geänderte Dateien, Tests, Risiken, nächste Aktion.
- Merged **nicht** selbst in `master` — das macht der Integrator nach
  Abnahmebelegen.

## Reviewer (z. B. Codex)
- Liest den Handoff, prüft **unabhängig** (Code, Tests, Gates).
- Schreibt `REVIEW.md` mit Findings.
- Findings werden nicht blind übernommen — der Implementer prüft sie.

## Regeln
- Pro Worktree genau ein schreibender Agent.
- Parallele Schreibarbeit nur über getrennte Worktrees/Branches.
- Implementer und Reviewer arbeiten nie im selben Worktree.
- Der Branch im Board und der Branch, auf dem committet wird, müssen
  identisch sein.
