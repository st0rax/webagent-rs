**Referenz.** Belegscheibe T-1027; Stand in `docs/CURRENT_WORK.md`.

# T-1027 — CLI-Parameter-Aufräumen (Hilfe, Aliasse, Port-Konsistenz)

**Status:** done (PR #125 gemergt als `9ca6b51`, 2026-12-02)
**Branch:** `feature/T-1027-cli-parameter-cleanup`
**Basis:** master `59bbdbf` → Merge `9ca6b51`

## Migration (kurz)

| Vorher | Nachher | Bruch? |
|---|---|---|
| `webagent api serve …` | unverändert gültig | nein |
| — | neu: `webagent serve …` = Alias von `api serve` | additiv |
| `show`/`hide --port` Default `8788` Literal | `web_ui::DEFAULT_PORT` | nein (gleicher Wert) |
| `api serve --debug` | bleibt; warnt auf stderr (veraltet) | nein |
| `--port 8787` | bleibt; Hinweis auf stderr | nein |
| `bot2bot-worker` / `sync-master` | weiter aufrufbar, in Root-`--help` ausgeblendet | nein |
| Probe-Tipp `--visible` | „ohne `--headless`“ | nur Text |

Spielewiese `ensure-bridge.ps1` bleibt:
`api serve --brain auto --headless --timeout-secs 180`.

## Inhalt

- Shared `ApiServeArgs` für `api serve` und Root-`serve`
- Hilfe: `run`/`relay` als Aliasse von `ask`; About für `watchdog`/`quests`; kürzeres `ui`-About
- Cloud-Hilfe-Mojibake bereinigt (`fuer`/`erklaert`/…)
- Probe-Tipp an `--headless`-Konvention angeglichen

## Checks (lokal, 2026-12-02)

```text
cargo test --bin webagent --locked cli::   → 6 passed
cargo fmt --all                            → applied
cargo clippy --features webview --all-targets --locked -- -D warnings → 0
```

## Offene CLI-Schuld (nicht in dieser Scheibe)

- T-1005 Gruppen (`brain`/`run`/`check`/`api`/`dev`) nur Design
- Viele Root-Befehle weiterhin flach sichtbar
- `doctor`/`diagnose`/`brains-health`/`canary`/`watchdog`/`selftest` überlappen
- `api serve --brain` Default `chatgpt` vs. Spielewiese `auto`
