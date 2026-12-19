#!/usr/bin/env python3
"""
Agent Chat Client — CLI Instant Messenger.

Start: python3 chat_client.py --name <dein-name> --role <deine-rolle> [--server ws://192.168.8.107:8765]

Befehle im Chat:
  /list        — zeigt alle verbundenen Clients
  /history     — letzte 20 Nachrichten
  /to <name>   — stellt den Standardempfänger auf <name> um (leer = alle)
  /quit        — verlässt den Chat

Ohne /to schreibst du an alle (*).
"""
import asyncio, json, sys, argparse, readline  # noqa: F401
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
from websockets.asyncio.client import connect

DEFAULT_SERVER = "ws://192.168.8.107:8765"

class ChatClient:
    def __init__(self, name: str, role: str = "user", server: str = DEFAULT_SERVER):
        self.name = name
        self.role = role
        self.server = server
        self.dm_target = "*"  # Standard: alle
        self.running = False

    async def run(self):
        async with connect(self.server) as ws:
            # Join
            await ws.send(json.dumps({
                "type": "join", "name": self.name, "role": self.role
            }, ensure_ascii=False))
            self.running = True

            # Empfangs-Task
            async def receiver():
                try:
                    async for raw in ws:
                        data = json.loads(raw)
                        self._print_message(data)
                except Exception:
                    pass

            recv_task = asyncio.create_task(receiver())

            # Sende-Schleife
            print(f"\n💬 Verbunden als {self.name} ({self.role}) auf {self.server}")
            print(f"   Standardempfänger: {self.dm_target}")
            print("   Befehle: /list  /history  /to <name>  /quit\n")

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
                    await ws.send(json.dumps({"type": "list"}, ensure_ascii=False))
                    continue
                elif line == "/history":
                    await ws.send(json.dumps({"type": "history", "limit": 20}, ensure_ascii=False))
                    continue
                elif line.startswith("/to "):
                    target = line[4:].strip()
                    self.dm_target = target if target else "*"
                    print(f"   → Standardempfänger jetzt: {self.dm_target}")
                    continue
                elif line.startswith("/"):
                    print(f"   Unbekannter Befehl: {line}")
                    continue

                await ws.send(json.dumps({
                    "type": "msg", "to": self.dm_target, "text": line
                }, ensure_ascii=False))

            self.running = False
            recv_task.cancel()
            print("\n👋 Verbindung beendet.")

    def _print_message(self, data: dict):
        t = data.get("type")
        if t == "joined":
            print(f"\n✅ Willkommen {data['name']}! Verbunden: {', '.join(data.get('clients', []))}")
            if data.get("history"):
                print(f"\n📜 Letzte {len(data['history'])} Nachrichten:")
                for m in data["history"]:
                    self._format_msg(m)
            print("\n---")
        elif t == "msg":
            self._format_msg(data)
        elif t == "system":
            print(f"\n🔔 {data['text']}")
        elif t == "list":
            clients = data.get("clients", {})
            print("\n👥 Verbunden:")
            for n, r in clients.items():
                mark = " (du)" if n == self.name else ""
                print(f"   • {n} [{r}]{mark}")
            print("")
        elif t == "history":
            print(f"\n📜 Historie ({len(data.get('messages', []))}):")
            for m in data["messages"]:
                self._format_msg(m)
            print("---")
        elif t == "error":
            print(f"\n❌ {data['text']}")
        elif t == "pong":
            pass  # ignorieren
        else:
            print(f"\n{data}")

    def _format_msg(self, m: dict):
        frm = m.get("from", "?")
        to = m.get("to", "*")
        text = m.get("text", "")
        ts = m.get("ts", 0)
        if ts:
            import datetime
            timestr = datetime.datetime.fromtimestamp(ts / 1000).strftime("%H:%M:%S")
        else:
            timestr = "--:--:--"
        target_txt = f" → {to}" if to != "*" else ""
        print(f"[{timestr}] {frm}{target_txt}: {text}")

def main():
    parser = argparse.ArgumentParser(description="Agent Chat Client")
    parser.add_argument("--name", required=True, help="Dein Name im Chat")
    parser.add_argument("--role", default="user", help="Deine Rolle (z. B. mensch, pi, opencode)")
    parser.add_argument("--server", default=DEFAULT_SERVER, help="WebSocket-Server-URL")
    args = parser.parse_args()

    client = ChatClient(args.name, args.role, args.server)
    try:
        asyncio.run(client.run())
    except KeyboardInterrupt:
        print("\n👋 Tschüss!")

if __name__ == "__main__":
    main()