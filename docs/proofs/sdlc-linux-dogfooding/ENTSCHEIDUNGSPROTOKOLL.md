# Entscheidungsprotokoll — SDLC-Lauf Linux-Dogfooding

**Erstellt:** 2026-12-18 (autonom, goal_aider.md §4.4)
**Leiter:** externe Projektleitung (ich, diese Session)
**Arbeitsbaum:** `/root/webagent-rs-sdlc` (eigener Worktree von `master`, HEAD dee1c0d)

## 1. Arbeitsgegenstand (§4.3 Stufe 2/5)

„Linux-Dogfooding-Fähigkeit" — lauffähige Bridge + Agenten-Kommunikation unter Linux,
Linux-Runbook-Beleg, vollständiger SDLC-Zyklus mit Ship-Welle nach Freigabe.

**Nicht-Ziele:** keine Refactorings außerhalb des Scopes; keine Änderung an
`AGENTS.md`/`START_HERE.md`; keine Windows-spezifische Härtung; fremde uncommittete
Arbeit im Haupt-Repo nicht überschreiben/committen.

## 2. Quelle

- `sdlc-dogfooding-goal-linux.md` (im Repo, massgebend für diesen Lauf)
- `goal_aider.md` (Harness-Regeln, Verbindliche Grundlage)
- `AGENTS.md` (zwölf Arbeitsdirektiven)
- `docs/WORK_CONTRACT.md` §4 (Abnahme-Checkliste)

## 3. Dateigrenze

- `/root/webagent-rs-sdlc/` (eigener Worktree, nichts außerhalb)
- `docs/CURRENT_WORK.md` + `.json` im selben Merge (Ship-Welle-Policy)
- Keine Änderung an `AGENTS.md`/`START_HERE.md`

## 4. Branch

`feature/sdlc-linux-dogfooding` (von `master` dee1c0d abgezweigt)

## 5. Gates

- `cargo fmt --all -- --check`
- `cargo test --lib` (Exit-Code + erwartete Testnamen)
- `cargo clippy --all-targets -- -D warnings`
- `cargo check --no-default-features` (CI-Zweig ohne WebView)
- Vorbestehende Fehler (T-1059-Invariante, `test_env_multiplier`,
  flaky `account_slots`) als vorbestehend dokumentieren

## 6. Fertigkriterium (Done)

Branch ist in `master` gemergt (`git branch --merged master`) + Review `APPROVED`
+ unabhängige Abnahme `WORK_CONTRACT.md` §4 + Release-Asset `webagent-linux-x86_64`
erstellt (Deploy erst nach Freigabe aus Release-Asset).

## 7. Infrastruktur-Stand (verifiziert)

| Komponente | Status |
|---|---|
| Bridge `:8788` | läuft (HTTP 200, OpenRC `webagent-bridge`) |
| agent_chat `:8765` | läuft (PID 30412, WS, SQLite-Persistenz) |
| WebKitGTK/GTK/libsoup + dev | installiert |
| Agenten-Konfig `~/webagent/data/agents/` | 7 Agenten vorhanden |
| WebView-Launcher | zurückgestellt (musl+WebView crasht beim Start — Known Issue) |

