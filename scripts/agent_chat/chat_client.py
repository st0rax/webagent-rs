#!/usr/bin/env python3
"""
Agent Chat Client v2 — CLI Instant Messenger mit Auth, Gruppen und Offline-Unterstützung.

Start:
  python3 chat_client.py --name <name> --role <rolle> [--server ws://192.168.8.107:8765]

Befehle im Chat:
  /list        — zeigt alle verbundenen Clients
  /history     — letzte 20 Nachrichten
  /to <name>   — Standardempfänger setzen (* = alle, #raum = Gruppe)
  /auth <token> — sich mit Token authentifizieren
  /whoami      — eigenen Namen und Token anzeigen
  /quit        — Chat verlassen

Ohne /to schreibt man standardmäßig an alle (*).
"""
import sys
import asyncio
import argparse
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from chat_client_lib import ChatClient, DEFAULT_SERVER


class CliChat:
    def __init__(self, name: str, role: str = "user", server: str = DEFAULT_SERVER):
        self.client = ChatClient(name, role=role, server=server)
        self.dm_target = "*"
        self.running = False

    def _fmt(self, m: dict):
        t = m.get("type")
        if t == "msg":
            frm = m.get("from", "?")
            to = m.get("to", "*")
            text = m.get("text", "")
            ts = m.get("ts", 0)
            import datetime
            timestr = datetime.datetime.fromtimestamp(ts / 1000).strftime("%H:%M:%S")
            target_txt = f" → {to}" if to != "*" else ""
            print(f"[{timestr}] {frm}{target_txt}: {text}")
        elif t == "system":
            print(f"🔔 {m.get('text', '')}")
        elif t == "error":
            print(f"❌ {m.get('text', '')}")
        elif t == "joined":
            clients = m.get("clients", {})
            print(f"\n✅ Willkommen {m.get('name')} ({m.get('role')})!")
            print(f"   Dein Token: {m.get('token', '')[:12]}... (zum späteren Auth nutzen)")
            print(f"   Verbunden: {', '.join(clients.keys())}")
            offline = m.get("offline_msgs", [])
            if offline:
                print(f"\n📥 {len(offline)} offline-Nachricht(en) nachgereicht:")
                for om in offline:
                    print(f"   • {om.get('from_name')}: {om.get('text')}")
            print("\n---")
        elif t == "list":
            clients = m.get("clients", {})
            print("\n👥 Verbunden:")
            for n, r in clients.items():
                mark = " (du)" if n == self.client.name else ""
                print(f"   • {n} [{r}]{mark}")
            print("")
        elif t == "history":
            msgs = m.get("messages", [])
            print(f"\n📜 Historie ({len(msgs)}):")
            for mm in msgs:
                self._fmt(mm)
            print("---")
        else:
            print(m)

    async def run(self):
        self.client.on_message = self._fmt
        self.client.on_system = self._fmt
        self.client.on_connect = lambda data=None: None
        self.client.on_disconnect = lambda: print("\n👋 Verbindung getrennt.")

        await self.client.connect()
        self.running = True

        print(f"\n💬 Verbunden als {self.client.name} ({self.client.role}) auf {self.client.server}")
        print(f"   Standardempfänger: {self.dm_target}")
        print("   Befehle: /list  /history  /to <name>  /auth <token>  /whoami  /quit\n")

        loop = asyncio.get_event_loop()
        while self.running:
            try:
                line = await loop.run_in_executor(None, sys.stdin.readline)
            except KeyboardInterrupt:
                break
            if not line:
                break
            line = line.strip()
            if not line:
                continue

            if line == "/quit":
                break
            elif line == "/list":
                await self.client._send_raw({"type": "list"})
                continue
            elif line == "/history":
                await self.client._send_raw({"type": "history", "limit": 20})
                continue
            elif line == "/whoami":
                print(f"\n   Name: {self.client.name}")
                print(f"   Rolle: {self.client.role}")
                print(f"   Token: {self.client.token or '(noch nicht gesetzt)'}")
                print(f"   Server: {self.client.server}\n")
                continue
            elif line.startswith("/to "):
                target = line[4:].strip()
                self.dm_target = target if target else "*"
                print(f"   → Standardempfänger jetzt: {self.dm_target}")
                continue
            elif line.startswith("/auth "):
                token = line[6:].strip()
                self.client.token = token
                await self.client._send_raw({"type": "auth", "name": self.client.name, "token": token})
                print(f"   → Auth-Token gesendet.")
                continue
            elif line.startswith("/"):
                print(f"   Unbekannter Befehl: {line}")
                continue

            await self.client.send_text(line, to=self.dm_target)

        self.running = False
        await self.client.disconnect()
        print("\n👋 Tschüss!")


def main():
    parser = argparse.ArgumentParser(description="Agent Chat Client v2 (CLI)")
    parser.add_argument("--name", required=True, help="Dein Name im Chat")
    parser.add_argument("--role", default="user", help="Deine Rolle (z. B. mensch, pi, opencode)")
    parser.add_argument("--server", default=DEFAULT_SERVER, help="WebSocket-Server-URL")
    parser.add_argument("--token", default=None, help="Auth-Token (optional)")
    args = parser.parse_args()

    client = CliChat(args.name, args.role, args.server)
    if args.token:
        client.client.token = args.token

    try:
        asyncio.run(client.run())
    except KeyboardInterrupt:
        print("\n👋 Tschüss!")


if __name__ == "__main__":
    main()