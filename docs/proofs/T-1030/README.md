**Referenz.** Belegscheibe T-1030; Stand in `docs/CURRENT_WORK.md`.

# T-1030 — CLI Root-Hilfe aufräumen (flache Aliasse hide)

**Status:** in progress → done nach Merge/Deploy  
**Branch:** `feature/T-1030-cli-root-help-cleanup`  
**Owner:** `local/cursor` / Author `local opencode`

## Before / After (Root-Hilfe)

### Before (master / T-1029-Stand, flache Liste)

Lange Commands-Liste mit sichtbaren Flat-Aliassen u. a. `run`, `login`,
`show`, `diagnose`, `relay`, `probe`, `survey`, `section`, `mode`, `menu`,
`toggle`, `shot`, `model`, `design-vote` neben den Gruppen — Nesting war da,
Hilfe wirkte unverändert flach.

### After (diese Scheibe)

```text
Commands:
  ask             …
  chat            …
  check           …
  brain           …
  dev             … [aliases: advanced]
  ui              …
  api             …
  serve           …
  swarm           …
  play / count / repl / wall / quests / measure-limits / workers / tui / benchmark
  help

Hinweis: flache Aliasse (login, diagnose, probe, run, relay, …) bleiben aufrufbar,
sind in der Root-Hilfe aber ausgeblendet — kanonisch unter ask / check / brain / dev.
```

Gruppen zuerst (`display_order`); flache Aliasse `hide = true`, Aufruf bleibt.

## Migration

| Vorher (sichtbar) | Nachher | Bruch? |
|---|---|---|
| `webagent login|show|…` in Root-Hilfe | hidden; kanonisch `brain …` | nein (Aufruf bleibt) |
| `webagent diagnose|doctor|…` | hidden; kanonisch `check …` | nein |
| `webagent probe|survey|…` | hidden; kanonisch `brain …` | nein |
| `webagent run|relay` | hidden; kanonisch `ask` / `ask --chat` | nein |
| `webagent design-vote` | hidden; kanonisch `dev design-vote` | nein |
| `webagent api serve` / `serve` | weiter sichtbar | nein |
| Spielewiese `ensure-bridge.ps1` | unverändert `api serve --brain auto …` | nein |

## Callable but hidden (Auswahl)

`run`, `relay`, `login`, `login-all`, `show`, `hide`, `diagnose`, `doctor`,
`verify`, `watchdog`, `runs-report`, `brains-health`, `canary`, `selftest`,
`maintenance-check`, `probe`, `survey`, `section`, `mode`, `menu`, `toggle`,
`shot`, `model`, `oobe`, `design-vote`, `autoresearch`, `autoresearch-self`,
`goal`, `plan`, `cloud`, `sync-master`, `bot2bot-worker`

## Checks

```text
cargo test --bin webagent --locked cli::   → 12 passed
  (inkl. root_help_blendet_flache_aliasse_aus + versteckte_root_aliasse_bleiben_parsebar)
cargo fmt --all -- --check
cargo clippy --features webview --all-targets --locked -- -D warnings
```

## Restschuld

- `run`-Gruppe (Leaf-Konflikt mit `run --task`)
- Optionales Nest `tui`/`benchmark` unter `dev`
- Harte Diagnose-JSON-Schema-Vereinheitlichung
