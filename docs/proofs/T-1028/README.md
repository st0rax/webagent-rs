**Referenz.** Belegscheibe T-1028; Stand in `docs/CURRENT_WORK.md`.

# T-1028 — CLI-Gruppen Slice 1 (check/brain/dev)

**Status:** in Arbeit → done nach Merge
**Branch:** `feature/T-1028-cli-groups-slice`
**Basis:** master `a5720a1`

## Migration (kurz)

| Vorher | Nachher | Bruch? |
|---|---|---|
| `webagent doctor …` | unverändert gültig (Root-Alias, Hilfe ausgeblendet) | nein |
| — | neu: `webagent check doctor …` usw. | additiv |
| `webagent login …` | unverändert; zusätzlich `brain login` | nein |
| `webagent autoresearch …` | unverändert; zusätzlich `dev autoresearch` / `advanced …` | nein |
| `api serve --brain` Default | weiter `chatgpt`; Hilfe erklärt Ops-`--brain auto` | nein |
| Spielewiese `ensure-bridge.ps1` | `api serve --brain auto …` unverändert | nein |

## Inhalt

- Gruppen `check` / `brain` / `dev` (`advanced`) mit Nested-Aliassen
- Shared Args-Structs; Root-Aliasse bleiben aufrufbar
- Diagnose-Orientierung in `check --help` (offline vs live vs selftest)
- Root-Hilfe blendet die verschobenen Diagnose-/Brain-/Dev-Nebenbefehle aus
- `run`-Gruppe **nicht** in dieser Scheibe (Leaf-Konflikt mit `run --task`)

## Checks (lokal)

```text
cargo test --bin webagent --locked cli::   → 8 passed
cargo fmt --all -- --check
cargo clippy --features webview --all-targets --locked -- -D warnings → 0
```

## Restschuld (nicht in dieser Scheibe)

- `run`-Gruppe (`ask`/`run`/`relay`/`repl`/…) wegen Leaf-`run`
- Selector-Werkzeuge unter `brain`/`dev` (model/survey/probe/…)
- Harte JSON-Vereinheitlichung der Diagnose-Pfade
- Optional: Default `api serve --brain` → soft env / nur Doku (Default bleibt chatgpt)
