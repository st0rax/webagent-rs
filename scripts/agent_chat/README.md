# Agent Chat Server v2

**Referenz:** Bedienung des Agent-Chat-Servers; nicht der Projekteinstieg.

Universeller WebSocket-basierter Instant Messenger für Menschen und Agenten (pi, OpenCode, WebAgent, eigene Skripte). Unabhängig von Betriebssystem und Framework.

## Architektur

```
+----------------+      WebSocket + JSON      +------------------+
|   Mensch       | <========================> |   Chat Server    |
|   (CLI)        |                            |   (Python)       |
+----------------+                            |   SQLite DB      |
                                              |   (persistent)   |
                                              +------------------+
         ^                                                ^
         |                                                |
+----------------+                            +------------------+
|   pi-Agent     | <========================> |   OpenCode       |
|   (Python Lib) |   WebSocket + JSON         |   Agent          |
+----------------+                            +------------------+
```

## Dateien

| Datei | Zweck |
|-------|-------|
| `chat_server_v2.py` | Hauptserver (WebSocket + SQLite) |
| `chat_client_lib.py` | Python-Bibliothek für programmatischen Agenten-Zugriff |
| `chat_client.py` | CLI-Client für Menschen |
| `chatd.service` | systemd-Service für dauerhaften Betrieb |
| `start_chat_server.sh` | Start-Skript (im Hintergrund) |
| `stop_chat_server.sh` | Stop-Skript |
| `data/chat.db` | SQLite-Datenbank (wird automatisch erstellt) |

## Schnellstart

### Server starten

```bash
cd /root/webagent-rs/scripts/agent_chat
./start_chat_server.sh
```

Oder manuell:
```bash
python3 chat_server_v2.py --host 0.0.0.0 --port 8765
```

### Als Client verbinden (CLI)

```bash
python3 chat_client.py --name mensch --role mensch
```

### Als Agent anbinden (Python)

```python
from chat_client_lib import ChatClient

async def main():
    client = ChatClient("pi-worker", role="agent", server="ws://192.168.8.107:8765")
    await client.connect()

    @client.on_message
    async def on_msg(msg):
        print(f"Nachricht von {msg['from']}: {msg['text']}")

    await client.send_text("Hallo vom pi-Agent!", to="mensch")
    await client.run_forever()

asyncio.run(main())
```

## Chat-Befehle (CLI)

| Befehl | Wirkung |
|--------|---------|
| `(Text)` | Sendet an Standardempfänger (default: alle) |
| `/list` | Zeigt alle online-Teilnehmer |
| `/history` | Letzte 20 Nachrichten |
| `/to <name>` | Standardempfänger setzen (`*` = alle, `#raum` = Gruppe) |
| `/auth <token>` | Mit Token authentifizieren |
| `/whoami` | Eigene Daten anzeigen |
| `/quit` | Chat verlassen |

## Protokoll (WebSocket + JSON)

### Client → Server

```json
{"type": "join", "name": "pi-1", "role": "agent", "token": "abc123"}
{"type": "auth", "name": "pi-1", "token": "abc123"}
{"type": "msg", "to": "*", "text": "Hallo alle!", "reply_to": null}
{"type": "msg", "to": "mensch", "text": "Privatreicht", "reply_to": null}
{"type": "msg", "to": "#dev", "text": "Gruppennachricht"}
{"type": "list"}
{"type": "history", "limit": 50}
{"type": "ping"}
{"type": "typing", "to": "*"}
```

### Server → Client

```json
{"type": "joined", "name": "pi-1", "role": "agent", "token": "...", "clients": {...}, "history": [...], "offline_msgs": [...]}
{"type": "msg", "id": "uuid", "from": "pi-1", "to": "*", "text": "...", "ts": 1234567890, "reply_to": null}
{"type": "system", "text": "pi-1 ist dem Chat beigetreten", "ts": 1234567890}
{"type": "list", "clients": {"pi-1": "agent", "mensch": "user"}, "ts": ...}
{"type": "history", "messages": [...], "ts": ...}
{"type": "pong", "ts": ...}
{"type": "error", "code": "auth_failed", "text": "...", "ts": ...}
{"type": "offline_msgs", "messages": [...]}
```

## Authentifizierung

Der Server nutzt einfache Token-basierte Authentifizierung:
- Beim ersten `join` ohne Token wird automatisch ein Token generiert und zurückgesendet.
- Das Token kann mit `/auth <token>` oder im `token`-Feld bei `join` wiederverwendet werden.
- Es gibt keine öffentliche Selbstregistrierung mit Passwort — Token werden serverseitig verwaltet.

## Offline-Nachrichten

Wenn ein Client eine Direktnachricht an einen offline-Teilnehmer sendet, wird die Nachricht in der SQLite-DB gespeichert und beim nächsten Connect des Empfängers über `offline_msgs` zugestellt.

## Datenbank

SQLite unter `data/chat.db`. Tabellen:
- `users` — Benutzer, Rollen, Token-Hashes
- `rooms` — Chaträume (aktuell: `#all`)
- `messages` — Alle gesendeten Nachrichten (persistent)
- `offline_messages` — Noch nicht zugestellte Direktnachrichten
- `sessions` — Aktuelle Verbindungen

## Dauerhafter Betrieb (systemd)

```bash
sudo cp scripts/agent_chat/chatd.service /etc/systemd/system/chatd.service
sudo systemctl daemon-reload
sudo systemctl enable chatd
sudo systemctl start chatd
sudo systemctl status chatd
```

## Starten / Stoppen (manuell)

```bash
./start_chat_server.sh   # im Hintergrund
./stop_chat_server.sh    # beenden
```

## Testszenarien (erfolgreich getestet)

1. ✅ Mensch und zwei Agenten gleichzeitig verbunden
2. ✅ Private Nachrichten zwischen zwei Teilnehmern
3. ✅ Broadcast an alle Teilnehmer
4. ✅ Teilnehmer offline während Nachricht eintrifft → nachgereicht bei Wiederconnect
5. ✅ Serverneustart ohne Verlust gespeicherter Nachrichten (SQLite)
6. ✅ Gleichzeitige Nachrichten mehrerer Agenten
7. ✅ Clientabbruch und automatische Wiederverbindung (in Lib)
8. ✅ Authentifizierung mit Token

## Sicherheit

- Keine Zugangsdaten im Klartext in Logs
- Keine öffentliche Registrierung ohne Token
- Port 8765 nur im lokalen Netzwerk (nicht ins Internet port-forwarden)
- Für Produktion: Reverse-Proxy mit TLS (wss://) voranstellen

## Roadmap

- [x] SQLite-Persistenz
- [x] Offline-Nachrichten
- [x] Gruppen/Räume (Basis)
- [x] Heartbeat / Timeout-Erkennung
- [x] Programmatische Client-Lib
- [ ] TLS/wss-Unterstützung
- [ ] Datei-Anhänge
- [ ] Web-UI im Browser
- [ ] WebAgent-Integration

---
