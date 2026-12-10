# Onboarding — für neue Agenten und Contributor

> **Referenz.** Verbindlicher Schnellstart fuer neue Agenten; die
> vollstaendigen Regeln stehen in `AGENTS.md` und `START_HERE.md`.

Du bist neu hier? Lies diese Datei (5 Min), dann starte.

## 1. Deine Rolle (wähle eine)

- **Implementer**: baut, committet, pusht. Hinterlässt einen Handoff
  (Basis-Commit, geänderte Dateien, Tests, Risiken, nächste Aktion).
- **Reviewer**: liest Handoff, prüft unabhängig, schreibt `REVIEW.md`.
  Findings werden nicht blind übernommen — sie werden geprüft.

Pro Worktree arbeitet **genau ein** schreibender Agent. Parallele Arbeit
nur über getrennte Worktrees/Branches.

## 2. Minimal-Read-Set (in dieser Reihenfolge)

1. `docs/AGENTS_QUICK.md` — Kurzreferenz (5 Min). Vollständig: `AGENTS.md`.2. `docs/CURRENT_WORK.md` — **nur die `## Jetzt`-Sektion** oben.
3. `docs/TASKBOARD.json` — freie Tasks wählen.
4. `docs/GIT_GLOSSAR.md` — Branch-Namensschema.

Alles andere (`docs/archive/`, tagebuch, quest, STATUS_LIVE) ist
Historie/Log — nicht lesen, außer du hast einen konkreten Grund.

## 3. Erste Befehle

```bash
git status --short --branch          # Wo bin ich?
git branch --show-current            # Welcher Branch?
cargo test --lib                     # Baseline grün?
```

## 4. Einen Task übernehmen

1. Freien Task in `docs/TASKBOARD.json` wählen (bevorzugt `onboarding: true`
   beim ersten Mal).
2. Dort eintragen: `status: "claimed"`, `owner`, `branch`, `claimed_at`.
3. Branch anlegen: `git switch -c feature/T-XXX-...`
4. Nur im `scope` des Tasks arbeiten. `context_files` im Task zeigt die
   relevanten Dateien.
5. Kleine Commits mit `scripts/commit-as-agent.ps1`.

## 5. Gates vor Commit

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

## 6. Context-Budget (wichtig für Agenten)

- Lies nicht mehr als nötig. Wenn du >5 Dateien gelesen hast ohne
  Edit oder Testlauf → stopp und frage.
- `context_files` im Task nutzen statt das Repo zu scannen.
- Lange stille Read-Serien ohne Ergebnis gelten als Stillstand.

## 7. Was NICHT zu tun ist

- Keine Secrets/Tokens/Profile lesen, kopieren oder committen.
- `data/` und `profiles/` nie committen.
- Keine Force-Pushes, keine History-Rewrites.
- Kein Tag/Release/Deploy ohne explizite Freigabe.
