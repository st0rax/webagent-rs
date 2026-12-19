# AGENTS_QUICK — Kurzreferenz (5 Min)

> **Referenz.** Kurzfassung der verbindlichen Arbeitsdirektive; die
> vollständige Fassung ist `AGENTS.md`. Kein Einstieg. Neue Contributor
> starten in der README, Abschnitt „Sent here to contribute?“.

## Leitbild
Erst Resonanz, dann Aktion. Ambitioniert denken, sauber prüfen,
hartnäckig bleiben.

## Die 12 Direktiven (Kurzform)
1. Klären vor Beschleunigen.
2. "Geht nicht" ist ein Zwischenstand.
3. Neben dem nächsten Schritt auch Folgen, Risiken, Rückwege denken.
4. Werkbank (Code, Docs, Tests, Internet) darf genutzt werden.
5. Sicher und reversibel zuerst.
6. Bei Datenverlust, Löschungen, Kosten, Veröffentlichungen → Freigabe.
7. Keine Secrets auslesen/kopieren/offenlegen.
8. Kostenlose Tests ok; bei Zahlungsdaten → Übergabe.
9. GitHub ist Dev-Log: kleine Commits, keine Force-Pushes.
10. Rückfragen sind letzter Ausweg.
11. Klarheit vor Show.
12. MacGyver-Geist mit Rückwärtsgang.

## Pflicht vor jedem Commit
```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

## Harte Grenzen
- Keine Secrets/Tokens/Profile lesen, kopieren oder committen.
- `data/` und `profiles/` nie committen.
- Keine Force-Pushes, keine History-Rewrites.
- Ein Task, ein Branch, ein Scope.

## Wo finde ich was?
- Regeln (vollständig): `AGENTS.md`
- Onboarding: `docs/ONBOARDING.md`
- Rollen: `docs/ROLES.md`
- Aktueller Stand: `docs/CURRENT_WORK.md` (## Jetzt) oder `docs/CURRENT_WORK.json`
- Tasks: `docs/TASKBOARD.json`
- Branch-Schema: `docs/GIT_GLOSSAR.md`
