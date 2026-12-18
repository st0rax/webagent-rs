# Linux-Runbook — WebAgent Dogfooding unter Linux (Alpine/musl)

**Erstellt:** 2026-12-18 (SDLC-Lauf T-1063, Phase 1 Design)
**Ziel:** Ersetzt das fehlende `dogfooding.md` für den Linux-Betrieb. Dokumentiert Dienste, Start-Befehle, Beobachtung und Fehlerbilder.

## 1. Umgebung

| Komponente | Wert |
|---|---|
| Host | p500 (192.168.8.107), Alpine Linux 3.25.1, musl |
| Repo | `/root/webagent-rs` (Worktree `/root/webagent-rs-sdlc` für SDLC-Lauf) |
| Rust Toolchain | `stable-x86_64-unknown-linux-musl` unter `/root/.rustup/toolchains/` |
| WebKitGTK | `webkit2gtk-4.1-dev`, `gtk+3.0-dev`, `libsoup3-dev` installiert |
| Arbeitsspeicher | 2.7 GB total, ~2 GB available |

## 2. Dienste

### 2.1 Bridge/API (`webagent api serve`)
- **Port:** `127.0.0.1:8788`
- **Start:** `rc-service webagent-bridge start` (OpenRC, persistent)
- **Env:** `WEBAGENT_API_KEY` (niemals ausgeben), `DISPLAY=:1` (falls WebView-Fenster)
- **Health:** `curl http://127.0.0.1:8788/` → HTTP 200
- **Log:** `/tmp/bridge.log`

### 2.2 agent_chat (WebSocket-Messaging)
- **Port:** `0.0.0.0:8765`
- **Start:** `python3 scripts/agent_chat/chat_server_v2.py --host 0.0.0.0 --port 8765`
- **DB:** `scripts/agent_chat/data/chat.db` (SQLite, Persistenz, Offline-Delivery)
- **WS-Test:** `curl http://127.0.0.1:8765/` → HTTP 426 (WS-Upgrade erwartet, normal)
- **Log:** `/tmp/chat_server_v2.log`

### 2.3 VNC / X (für WebView-Fenster, optional)
- **Xvnc:** `:1` auf Port `5901`, Passwort `vnc12345` (in `/root/.vnc/passwd`)
- **Start:** `Xvnc :1 -geometry 1280x800 -depth 24 -SecurityTypes VncAuth -rfbauth /root/.vnc/passwd`
- **Wrapper:** `/usr/local/bin/chromium` (erzwingt `--no-sandbox`, erforderlich als Root)

## 3. Start-Befehle (kopierfertig)

```bash
# 1. Bridge starten (falls nicht laufen)
rc-service webagent-bridge start
# oder manuell:
WEBAGENT_API_KEY=lokaltestkey ./target/debug/webagent api serve

# 2. Health-Check
curl -s http://127.0.0.1:8788/   # erwartet HTTP 200

# 3. agent_chat starten (falls nicht laufen)
python3 scripts/agent_chat/chat_server_v2.py --host 0.0.0.0 --port 8765 &

# 4. WebView-Binary (static, kein webview-Feature)
./target/debug/webagent --version   # webagent 0.12.30
./target/debug/webagent ui --no-open --port 8788   # Web-UI (Loopback nur)

# 5. VNC (falls WebView-Fenster benötigt)
DISPLAY=:1 chromium --no-sandbox --disable-gpu about:blank
```

## 4. Beobachtung

| Was | Befehl |
|---|---|
| Bridge läuft? | `rc-service webagent-bridge status` |
| agent_chat läuft? | `ps aux | grep chat_server_v2` |
| Ports lauschen? | `netstat -tlnp \| grep -E '8788|8765|5901'` |
| VNC-Desktop? | `ps aux | grep Xvnc` |
| Prozesse? | `ps aux \| grep webagent` |

## 5. Fehlerbilder unter Linux

| Symptom | Ursache | Abhilfe |
|---|---|---|
| `Error relocating: __res_init: symbol not found` | glibc-Binary auf musl | statisch gebautes Binary verwenden |
| `cargo build` SIGSEGV in `serde_core` / `proc-macro2` | musl-Linker-Wrapper greift Build-Scripts an | Linker-Wrapper nur für finales Binary, nicht Build-Scripts |
| `WebView-Feature nicht aktiviert` | Binary ohne `--features webview` gebaut | mit `--features webview` bauen (oder auf static ohne WebView ausweichen) |
| `Running as root without --no-sandbox` | Chromium als Root | Wrapper `/usr/local/bin/chromium` mit `--no-sandbox` |
| `SIGSEGV beim Start des webview-Binary` | defekter dynamischer musl-Link (via Crude-Wrapper) | static-pie Binary verwenden, WebView-Launcher zurückgestellt |
| `permission denied` bei SSH p500 | kein Key in `authorized_keys` | Public-Key einfügen oder Passwort nutzen |

## 6. Bekannte Probleme (Known Issues)

1. **WebView-Launcher nicht verfügbar:** Das webview-Binary crasht beim Start (musl-Linker-Problem). static-pie Binary läuft, hat aber kein webview-Feature. Login/Chat-Fenster im Browser funktionieren nicht.
   - Workaround: CLI/Bridge + `agent_chat` für Agenten-Kommunikation nutzen.
2. **Kein GitHub-Push von dieser Umgebung:** Keine GitHub-Credentials vorhanden. Push/Merge/Tag/Release erfolgt aus einem Kontext mit Zugriff (nicht hier).
3. **Keine API-Keys in `webagent`:** Projektvorgabe — Keys bleiben außerhalb.

## 7. Abnahme-Checkliste (WORK_CONTRACT.md §4)

- [ ] Bridge `:8788` liefert HTTP 200
- [ ] agent_chat `:8765` akzeptiert WS-Verbindungen
- [ ] `cargo check --no-default-features` grün
- [ ] `cargo test --lib` grün (vorbestehende Fehler dokumentiert)
- [ ] `cargo clippy --all-targets -- -D warnings` grün
- [ ] `cargo fmt --all -- --check` grün
- [ ] `docs/CURRENT_WORK.md` + `.json` aktuell
- [ ] Review `APPROVED` (unabhängig)
- [ ] Unabhängige Abnahme bestanden

## 8. Quellen

- `sdlc-dogfooding-goal-linux.md` — Arbeitsauftrag für diesen Lauf
- `goal_aider.md` — Harness-Regeln, Verbindliche Grundlage
- `docs/DOGFOODING.md` — Bridge-Protokoll-/Tutorial-Referenz (Windows-Ursprung)
- `AGENTS.md` — zwölf Arbeitsdirektiven