**Referenz.** Belegscheibe T-1029; Stand in `docs/CURRENT_WORK.md`.

# T-1029 — CLI-Cleanup Slice 2 (ask + Selector unter brain)

**Status:** done  
**Branch:** `feature/T-1029-cli-cleanup-slice`  
**Basis:** master `61fc944`  
**Merge:** PR **#127** → master `487a56a` (CI + Android/aarch64 success)

## Migration (kurz)

| Vorher | Nachher | Bruch? |
|---|---|---|
| `webagent ask --task …` | unverändert kanonisch (Default = Auto-Pfad) | nein |
| `webagent run --task …` | Alias von `ask --auto`; Claim/Proof nur auf `run` | nein |
| `webagent relay --message …` | Alias von `ask --chat`; Flags auch via `ask --chat` | nein |
| `webagent probe|survey|…` | Root-Aliasse bleiben; neu: `brain probe` usw. | nein |
| `webagent design-vote …` | Root-Alias bleibt; neu: `dev design-vote` | nein |
| `api serve --brain` Default | weiter `chatgpt`; Ops `--brain auto` | nein |
| Spielewiese `ensure-bridge.ps1` | unverändert | nein |

## Inhalt

- **ask-Zentrierung:** Hilfe/Docs; `ask --chat` mit `--timeout`/`--model`/`--message-file`
- **Selector-Nest:** `probe`/`survey`/`section`/`mode`/`menu`/`toggle`/`shot`/`model` unter `brain`
- **Soft:** `check --help` JSON-Orientierung; `ui` Hilfe/Defaults; `design-vote` unter `dev`
- **`run`-Gruppe:** weiter deferred (Leaf-Konflikt mit `run --task`)

## Checks

```text
cargo test --bin webagent --locked cli::   → 10 passed
cargo fmt --all -- --check
cargo clippy --features webview --all-targets --locked -- -D warnings → 0
CI master 487a56a: CI + aarch64 success
```

## Deploy Spielewiese

- `webagent 0.12.0 (487a56ae0)`
- SHA-256 `4DD429978D7252F57B651CFC32ECF26F9B493E98324F7ED11C89703AA7080A06`
- Doctor + test-bridge 9/9; Beleg
  `docs/proofs/deploy-T-1029-spielewiese-2026-12-02/`

## Restschuld (nicht in dieser Scheibe)

- `run`-Gruppe (clap Leaf vs. Gruppe)
- Harte Diagnose-JSON-Schema-Vereinheitlichung
- Optionales Nest von `tui`/`benchmark` unter `dev`
- Feature-Ausbau von design-vote/count/swarm bewusst out-of-scope
