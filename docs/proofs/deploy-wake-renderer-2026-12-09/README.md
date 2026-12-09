**Referenz.** Deploy-Beleg v0.12.4 in die Spielewiese — Integrator opencode, 2026-12-09 17:50–17:53.

# Deploy webagent 0.12.4 (a68cf6081) → Desktop\spielewiese

## Ablauf

- Quelle: Release-Asset `webagent-windows-x86_64.exe` von `v0.12.4`
  (SHA-256 gegen `.sha256`-Asset verifiziert:
  `115655488060c208c23c76ff80793fd6831c155b54a38edee581e50909afbd2a`).
- `deploy-release.ps1 -SourceExe <asset> -Version v0.12.4` → **DEPLOY_OK**
  2026-12-09 17:53:06, Backup `backups\deploy-20261209-175005\`.
- `state.json` aktualisiert: `binary_sha256` = `11565548…AFBD2A`,
  `binary_version` = `webagent 0.12.4 (a68cf6081)`; Loader-SHA unverändert
  `465A7DDF…EA0A6F`.
- **Doctor:** `PASS: Setup konsistent` (alle Checks OK).
- **test-bridge:** 9/9 OK → `PASS: Bridge vollstaendig gruen`
  (health, modellkatalog, auth x2, chat/completions, messages, responses,
  streaming, opencode tool-loop).
- Bridge läuft: `http://127.0.0.1:8788`.
- `playground\webagent.exe` + `playground\WebView2Loader.dll` per Copy
  aktualisiert und per SHA-256 gegen die Produktiv-Dateien verifiziert
  (hash-identisch).

## Befunde aus dem Deploy (offen bzw. Workaround)

1. **Erste zwei Deploy-Versuche scheiterten am Rollback:** Doctor lief rot
   (s.u.), der Rollback konnte die alte EXE nicht zurückspielen, weil
   zwischenzeitlich eine Bridge mit der NEUEN EXE lief (Watchdog/Doctor
   starten die Bridge neu) → exe/state inkonsistent. Workaround: vor dem
   Deploy alle `webagent`-Prozesse stoppen und `webview2-gnu` intakt halten,
   dann läuft `deploy-release.ps1` in einem Zug durch.
2. **`webview2-gnu` ist kein Clutter:** Doctor-Check `WebView2-Linkvorbereitung
   intakt` braucht `webview2-gnu\WebView2Loader.dll` (Hash = state.json) und
   `webview2-gnu\libWebView2Loader.dll.a`. Das Verzeichnis wurde bei der
   Spielewiese-Aufraeumung irrtuemlich geloescht und per
   `ensure-webview2-link.ps1` (Quelle: `~/.cargo/registry/.../webview2-com-sys-*/x64/WebView2Loader.dll.lib`)
   wiederhergestellt. Nicht wieder loeschen.
