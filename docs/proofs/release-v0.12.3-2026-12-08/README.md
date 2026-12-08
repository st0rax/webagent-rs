**Referenz.** Release- und Deploy-Beleg v0.12.3 (Coding-Agent-Restore); Task T-1057 in `docs/TASKBOARD.json`.

# Release v0.12.3 + Spielewiese-Deploy (2026-12-08)

## Inhalt

- PR #173 (`feature/chat-coding-agent`) nach `master` gemergt (Merge-Commit `779844c`).
  - WIP aus der Grok-Session gesichert + auf `87f8218` rebased (`543fbf7`).
  - `fix(chat): TurnEvent nicht mehr hinter tui-Feature gaten` (`9e8eb4b`) —
    ohne diesen Fix brach jeder Build ohne `--features tui` (E0432 in `chat_agent.rs`).
  - `fmt: cargo fmt --all (CI fix)` (`5296e6a`) — CI war rot wegen rustfmt-Diffs.
- Version bump `0.12.2` → `0.12.3` (`e48d839` + Lockfile `1c7cc90`). Tag `v0.12.3` @ `1c7cc90`.

## Build

- `cargo +stable-x86_64-pc-windows-gnu build --locked --release --features tui`
  (Default-Feature `webview` aktiv; WinLibs `windres` auf PATH)
- `--version`: `webagent 0.12.3 (1c7cc9085)`
- EXE SHA-256: `9D734BF93DD106BDFAEFC6AAA456FDC4C733B69AA837BDD1F94BDF0175B6DB57`
- WebView2Loader.dll SHA-256: `465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F` (unverändert)

## GitHub-Release

- https://github.com/st0rax/webagent-rs/releases/tag/v0.12.3
- Assets: `webagent.exe`, `WebView2Loader.dll`

## Spielewiese-Deploy

- `deploy-release.ps1 -SourceExe target\release\webagent.exe -Version v0.12.3`
  (voller Lauf inkl. Doctor + test-bridge, kein SkipVerify)
- `DEPLOY_OK 9D734BF9…B6DB57` am 2026-12-08 13:53 in `logs\deploy.log`
- Doctor: `PASS: Setup konsistent.` (23/23)
- test-bridge: `PASS: Bridge vollständig grün.` (9/9 inkl. OpenCode-Tool-Loop, responses, SSE)
- Backup der Vorgänger-EXE: `backups\deploy-20261208-134944\`
- `state.json`: `binary_sha256 = 9D734BF9…`, `binary_version = webagent 0.12.3 (1c7cc9085)`
- Bridge danach: `http://127.0.0.1:8788`

## Rollout zweiter PC

- SMB-Freigabe `spielewiese` → `C:\Users\lonov\Desktop\spielewiese`
  (`\\lenovosiris\spielewiese` / `\\192.168.8.135\spielewiese`).
- Hash über die Freigabe gelesen = `9D734BF9…B6DB57` (identisch zu live + state.json).
- Alternativ: GitHub-Release v0.12.3 (Assets oben).

## Tests vor Release

- `cargo test -p webagent-core --lib tool_runner` → 6/6 ok
- `cargo test -p webagent-tui --features tui,test-support --lib chat_agent` → 6/6 ok
- Launcher-Smoke: `launcher --no-open` bindet Loopback, `GET /` HTTP 200 (8.761 B)
- Code-Pfad: `webagent chat` (ohne `--no-tools`/`--dry-run`) → `chat_agent::run_agent_turn`
  mit `ManagedToolRunner` + Browser-Tools read/bash/edit/write

## Offen

- T-1053..T-1056 bleiben freie Phase-22-Folge-Tasks (unbearbeitet).
