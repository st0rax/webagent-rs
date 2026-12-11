**Referenz.** Prozess „Docs-Steward am Quell-Commit“; laufender Stand in
`docs/CURRENT_WORK.md`. Cursor-Rule: `.cursor/rules/docs-steward.mdc`
(Ergaenzung Hygiene: `.cursor/rules/ship-wave.mdc`, `AGENTS.md` §5a).

# Docs-Steward am Quell-Commit

## Zweck

Docs, Push und **oeffentliches Binary** gehoeren zur Quelle — nicht als
Nacharbeit nach dem Test. Frueher: Docs vernachlaessigt, Binary nur lokal →
beim Testen fehlte genau der Stand, den man herunterladen koennen muss.

## Produktwahrheit: GitHub-Binary

1. Jeder sinnvolle Code-Ship: Push nach `origin` **und** GitHub Release/Asset
   aktualisieren (`v*`-Tag → Workflow `release.yml`, Asset z. B.
   `webagent-windows-x86_64.exe`).
2. Spielewiese-Deploy ohne vorheriges/gleichzeitiges GitHub-Publish ist
   **nicht erledigt**.
3. Launcher-**[Update]** holt von GitHub Releases — das ist die Soll-Quelle.
4. Lokal gebaute EXE (`target\…`) ist Werkbank, **kein** Produktstand.

Kurz: **kein lokal-only EXE als Produktstand.**

## Pflicht fuer Feature-Agents

Vor Merge / vor „fertig“ entweder:

- Docs + Steward-Checkliste selbst erledigen (CURRENT_WORK, Belege, Push,
  Release-Pfad anstossen bzw. Integrator klar handoffen), **oder**
- explizit Docs-Steward-Handoff (Subagent/Task) — Merge erst danach.

Einmalige GitHub-Pflege-Sessions ersetzen diesen Dauerprozess nicht.

## Soft-Hook

`.cursor/hooks.json` → `stop` → `docs-steward-check.ps1`: erinnert fail-open,
wenn Code-Pfade geaendert wurden ohne `docs/CURRENT_WORK.md|.json` in derselben
Welle. Blockiert nicht; `loop_limit: 1`.
