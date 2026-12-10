**Referenz.** Deploy-Beleg v0.12.5 auf der Spielewiese (SMB-Lease-Fix) — Integrator opencode, 2026-12-10.

# Deploy v0.12.5 → Desktop\spielewiese (2026-12-10)

## Ablauf

1. Asset `webagent-windows-x86_64.exe` von Release v0.12.5 gezogen,
   SHA-256 gegen `.sha256`-Asset verifiziert:
   `b955c7b91d2497fa6a99f7e5096da72cab9924afa5c900bba506599cd10ba540`
   (`webagent 0.12.5 (14bf4234a)`).
2. **Alle `webagent`-Prozesse gestoppt** (Deploy-Lektion vom 09.12.: Doctor/
   Watchdog starten die Bridge mit der neuen EXE neu, dann ist die alte EXE
   gelockt und der Rollback scheitert).
3. `deploy-release.ps1 -SourceExe <asset> -Version v0.12.5` aus
   `C:\Users\lonov\Desktop\spielewiese`:
   - Wartungsflag → Bridge stoppen → EXE tauschen → state.json aktualisieren
     → Bridge starten → Doctor + test-bridge → Flag entfernen.
   - **DEPLOY_OK 2026-12-10 01:46:47**, SHA `B955C7B9…BA540`.
   - Backup: `backups\deploy-20261210-014340`.
   - Bridge: `http://127.0.0.1:8788` PID 37192.
   - **Doctor: `PASS: Setup konsistent.`**
   - **test-bridge 9/9 OK → `PASS: Bridge vollstaendig gruen.`**
     (health, modellkatalog, auth ohne/falscher Token, chat/completions,
     messages, responses, SSE, opencode tool-loop).
4. `state.json`: `binary_sha256=B955C7B9…BA540`,
   `binary_version=webagent 0.12.5 (14bf4234a)`,
   `webview2_loader_sha256=465A7DDF…EA0A6F` (unveraendert).
5. `playground\` synchronisiert: `webagent.exe` + `WebView2Loader.dll`
   hash-identisch zum Root (`b955c7b9…ba540` / `465a7ddf…ea0a6f`).

## Wirkung des Fix

Mit v0.12.5 legen PCs, deren `profiles/` auf einem SMB-Share liegt (UNC oder
Netzlaufwerk), swarm-Laufzeit-Leases unter `%LOCALAPPDATA%\webagent\profiles\swarm\`
an statt auf dem Share; der Owner-Marker traegt zusaetzlich den Hostnamen.
Damit: kein `refusing cleanup of profile owned by …` mehr cross-machine und
kein cross-machine Reclaim fremder Leases (T-804). Lokale Setups ohne Share
sind unveraendert (alle swarm-Pfade bleiben unter der lokalen profiles/-Basis).
