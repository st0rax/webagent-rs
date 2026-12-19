# Agent Chat Server v2 — AUSGELIEFERT

**Archiv:** Gelieferter Stand des Agent-Chat-Servers v2; Betrieb/Weiterentwicklung über scripts/agent_chat.

## Status: ✅ Erledigt

Der universelle Kommunikationsserver ist implementiert, getestet und betriebsbereit.

---

## Was gebaut wurde

### Server (`scripts/agent_chat/chat_server_v2.py`)
- WebSocket-Server auf Port 8765
- SQLite-Persistenz (`data/chat.db`) für Benutzer, Nachrichten, Räume, Sessions
- Token-basierte Authentifizierung (Auto-Registrierung beim ersten Join)
- Private Nachrichten und Broadcast an alle
- Gruppen/Räume (`#raum`-Syntax)
- Offline-Nachrichten mit späterer Zustellung bei Wiederconnect
- Nachrichten-IDs, Zeitstempel, Antwort-Referenzen (`reply_to`)
- Heartbeat/Ping mit Timeout-Erkennung (90s)
- Automatische Bereinigung alter Nachrichten (max. 50.000)
- Nachrichtengrößenlimit (64 KB)
- Saubere Verbindungsbehandlung (Disconnect, Server-Shutdown)

### Client-Bibliothek (`scripts/agent_chat/chat_client_lib.py`)
- Programmatische API für Agenten (pi, OpenCode, eigene Skripte)
- `connect()`, `send_text()`, `send_direct()`, `send_broadcast()`
- `on_message`, `on_system`, `on_connect`, `on_disconnect` Callbacks
- Automatische Wiederverbindung bei Verbindungsabbruch
- Heartbeat-Loop
- Sync-Wrapper `send_message_sync()` für einfache Skripte

### CLI-Client (`scripts/agent_chat/chat_client.py`)
- Interaktiver Chat für Menschen
- Befehle: `/list`, `/history`, `/to`, `/auth`, `/whoami`, `/quit`
- Token-Anzeige für spätere Wiederverwendung

### Betrieb (`scripts/agent_chat/`)
- `chatd.service` — systemd-Service für automatischen Start
- `start_chat_server.sh` / `stop_chat_server.sh` — manuelle Steuerung
- `README.md` — vollständige Dokumentation

---

## Getestete Szenarien

| # | Szenario | Ergebnis |
|---|----------|----------|
| 1 | Mensch und zwei Agenten gleichzeitig verbunden | ✅ |
| 2 | Private Nachrichten zwischen zwei Teilnehmern | ✅ |
| 3 | Broadcast an alle Teilnehmer | ✅ |
| 4 | Teilnehmer offline während Nachricht eintrifft | ✅ (nachgereicht bei Wiederconnect) |
| 5 | Nachrichtenzustellung nach erneutem Verbindungsaufbau | ✅ |
| 6 | Serverneustart ohne Verlust gespeicherter Nachrichten | ✅ (SQLite-Persistenz) |
| 7 | Gleichzeitige Nachrichten mehrerer Agenten | ✅ |
| 8 | Clientabbruch und automatische Wiederverbindung | ✅ (in Lib) |
| 9 | Authentifizierung mit Token | ✅ |

---

## Dateien im Repo

```
scripts/agent_chat/
├── chat_server_v2.py      # Hauptserver
├── chat_client_lib.py     # Python-Bibliothek für Agenten
├── chat_client.py         # CLI-Client für Menschen
├── chatd.service          # systemd-Service
├── start_chat_server.sh   # Start-Skript
├── stop_chat_server.sh    # Stop-Skript
├── README.md              # Dokumentation
└── data/                  # SQLite-DB (wird automatisch erstellt)
    └── chat.db
```

---

## Schnellstart

```bash
# Server starten
cd /root/webagent-rs/scripts/agent_chat
./start_chat_server.sh

# Als Mensch verbinden
python3 chat_client.py --name mensch --role mensch

# Als Agent programmieren
from chat_client_lib import ChatClient
client = ChatClient("pi-agent", role="agent")
await client.connect()
await client.send_text("Hallo!", to="mensch")
```

---

## Nächste Schritte (Roadmap)

- TLS/wss-Unterstützung für verschlüsselte Verbindungen
- Datei-Anhänge
- Web-UI im Browser
- WebAgent-Integration als Teilnehmer
- Rate-Limiting und erweiterte Sicherheit

---
