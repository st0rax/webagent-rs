**Referenz.** Deploy-Beleg Spielewiese nach der Coding-Agent-Regression; Betriebsstand in `Desktop\spielewiese\STATUS.md`.

# Deploy Spielewiese — Coding-Agent-Chat (2026-12-08)

Kein neuer Semver-Tag, kein GitHub-Release. Die Spielewiese lief nach zwei
Fehl-Deploys auf `webagent 0.12.0 (68e6852a1+dirty)`, also einem Build vom
alten Feature-Basis-Commit ohne `chat_agent`/`tool_runner`. Auch der
master-Build `87f8218` enthaelt die Coding-Agent-Dateien nicht (WIP war
untracked). Damit schrieben Chat-Sessions nur `session_start` und starben.

## Ausgangslage

- Produktiv vor dem Tausch: `webagent 0.12.0 (68e6852a1+dirty)`, SHA-256
  `1F9EC11DE2E719D1A44B630A2E58D4CBFC094F9F6115A8B5AB356CB0196C4D2B`
- Regression-Deploy master `87f8218`: `webagent 0.12.2 (87f821835)`, SHA-256
  `AC41C19A...` — nur `Terminal-Chat`, kein `ManagedToolRunner`
- Uncommitted WIP aus der Grok-Session (36 Dateien, u. a.
  `crates/webagent-core/src/tool_runner.rs`, `crates/webagent-tui/src/chat_agent.rs`)
  lag auf `feature/chat-coding-agent` (Basis `68e6852`)

## Aufarbeitung

- WIP als Commit `543fbf7` gesichert, Rebase auf `origin/master` `87f8218`;
  5 Konflikte (`config/paths.rs`, `src/cli/mod.rs`, `src/commands/ops.rs`)
  waren rein kosmetisch, Master-Seite uebernommen.
- `crates/webagent-tui/src/chat_tui.rs`: `#[cfg(feature = "tui")]` von
  `TurnEvent` entfernt (Commit `9e8eb4b`). `chat_agent` wird unabhaengig vom
  tui-Feature kompiliert und importiert `TurnEvent`; ohne den Fix bricht
  jeder Build ohne `--features tui` (E0432) und `cargo check --all-targets`.
- Tests: `webagent-core --lib tool_runner` 6/6,
  `webagent-tui --features tui,test-support --lib chat_agent` 6/6.

## Build

- Quelle: `C:\Users\lonov\webagent-rs`, Branch `feature/chat-coding-agent` @ `9e8eb4b`
- Toolchain: `stable-x86_64-pc-windows-gnu`, WinLibs `windres`/`gcc` aus
  `%LOCALAPPDATA%\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_*`
- Befehl: `cargo build --locked --release --features tui` (Default-Feature
  `webview` bleibt aktiv, entspricht `--no-default-features --features tui,webview`)
- `--version`: `webagent 0.12.2 (9e8eb4b7c)`
- SHA-256:
  `BFB7A5DCE6456DAB4C8849B42BF0C9BDA5B4C82D71121028C0C16196BDA7DCAC`
- `WebView2Loader.dll` unveraendert
  (`465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`)

## Austausch

- `deploy-release.ps1 -SourceExe target\release\webagent.exe -SkipVerify`
  (SkipVerify wegen der bekannten Doctor-Drifts; Doctor und test-bridge
  danach separat gelaufen)
- `DEPLOY_OK` im `logs\deploy.log`; `state.json` traegt neue SHA und
  `binary_version = webagent 0.12.2 (9e8eb4b7c)`
- Backup der alten EXE: `backups\deploy-20261208-073449\`
- Bridge: `http://127.0.0.1:8788`

## Verifikation

- Doctor: `PASS: Setup konsistent.` (23/23, inkl. „Alle 10 webagent-Modelle")
- `test-bridge`: `PASS: Bridge vollstaendig gruen.` (9/9 inkl. OpenCode-Tool-Loop,
  `/v1/messages`, `/v1/responses`, SSE)
- Erster `test-bridge`-Lauf: 8/9, `responses` einmalig 502. Einzelwiederholung
  desselben Requests: HTTP 200 mit `RESPONSES_OK`; zweiter Vollauf 9/9.
- Launcher-Smoke aus der Quell-EXE: `launcher --no-open` bindet Loopback-Port,
  `GET /` HTTP 200 (8.761 Byte), Prozess danach beendet.
- Code-Pfad geprueft: `webagent chat` (ohne `--no-tools`, ohne `--dry-run`)
  ruft `chat_tui::run_chat(..., enable_tools=true)` →
  `chat_agent::run_agent_turn` mit `ManagedToolRunner` und den vier
  Browser-Tools `read`/`bash`/`edit`/`write`.

## Ausrollen auf den zweiten PC

- SMB-Freigabe `spielewiese` zeigt auf `C:\Users\lonov\Desktop\spielewiese`
  (`\\lenovosiris\spielewiese`, alternativ `\\192.168.8.135\spielewiese`).
  Der neue Stand liegt dort als `webagent.exe` + `WebView2Loader.dll`.
- Kein laufender Prozess auf der Freigabe blockierte den Tausch
  (`Get-SmbOpenFile` leer).

## Offen

- Branch ist lokal; kein Push, kein PR, kein Tag/Release (Freigabe offen).
- `state.json.release_tag` bleibt `v0.12.0`, `upstream_master` bleibt
  `68e6852` (Patch-Baseline; nicht angefasst).
