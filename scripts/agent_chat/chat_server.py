#!/usr/bin/env python3
"""
Agent Chat Server — Instant Messenger für pi, opencode, Menschen und alle anderen.

Start: python3 chat_server.py [--port 8765] [--host 0.0.0.0]

Clients verbinden sich per WebSocket und senden JSON:
  {"type": "join", "name": "pi-laptop", "role": "agent"}
  {"type": "msg", "to": "*", "text": "Hallo alle!"}
  {"type": "msg", "to": "opencode-windows", "text": "Tic toc!"}
  {"type": "list", }   -> liefert alle verbundenen Clients
  {"type": "history", "limit": 20} -> letzte Nachrichten

Der Server sendet zurück:
  {"type": "joined", "name": "...", "clients": [...]}
  {"type": "msg", "from": "...", "to": "*", "text": "...", "ts": ...}
  {"type": "msg", "from": "...", "to": "specific", "text": "...", "ts": ...}
  {"type": "list", "clients": [...]}
  {"type": "history", "messages": [...]}
  {"type": "error", "text": "..."}
"""
import asyncio, json, time, uuid, argparse, sys
from pathlib import Path
from websockets.asyncio.server import serve
from websockets.exceptions import ConnectionClosed

HISTORY_LIMIT = 200
history = []  # Liste von dicts

clients = {}  # name -> {"ws": WebSocket, "role": str, "joined_at": float}

async def broadcast(msg_dict):
    """Nachricht an alle verbundenen Clients senden."""
    dead = []
    payload = json.dumps(msg_dict, ensure_ascii=False)
    for name, info in clients.items():
        try:
            await info["ws"].send(payload)
        except Exception:
            dead.append(name)
    for name in dead:
        clients.pop(name, None)

async def send_to(name, msg_dict):
    """Nachricht an einen bestimmten Client."""
    info = clients.get(name)
    if info:
        try:
            await info["ws"].send(json.dumps(msg_dict, ensure_ascii=False))
            return True
        except Exception:
            clients.pop(name, None)
    return False

async def handler(ws):
    name = None
    try:
        async for raw in ws:
            try:
                data = json.loads(raw)
            except json.JSONDecodeError:
                await ws.send(json.dumps({"type": "error", "text": "Ungültiges JSON"}, ensure_ascii=False))
                continue

            t = data.get("type")

            if t == "join":
                name = data.get("name") or f"anon-{uuid.uuid4().hex[:6]}"
                role = data.get("role", "user")
                if name in clients:
                    await ws.send(json.dumps({"type": "error", "text": f"Name {name} bereits vergeben"}, ensure_ascii=False))
                    continue
                clients[name] = {"ws": ws, "role": role, "joined_at": time.time()}
                # Historie senden
                recent = history[-HISTORY_LIMIT:] if history else []
                await ws.send(json.dumps({
                    "type": "joined", "name": name, "role": role,
                    "clients": list(clients.keys()),
                    "history": recent
                }, ensure_ascii=False))
                # Allen anderen melden
                await broadcast({
                    "type": "system", "text": f"{name} ({role}) ist dem Chat beigetreten",
                    "ts": int(time.time() * 1000)
                })
                print(f"[CHAT] {name} ({role}) verbunden. Gesamt: {len(clients)}")

            elif t == "msg":
                if not name:
                    await ws.send(json.dumps({"type": "error", "text": "Zuerst joinen"}, ensure_ascii=False))
                    continue
                to = data.get("to", "*")
                text = data.get("text", "").strip()
                if not text:
                    continue
                msg = {
                    "type": "msg",
                    "from": name,
                    "to": to,
                    "text": text,
                    "ts": int(time.time() * 1000)
                }
                history.append(msg)
                if len(history) > HISTORY_LIMIT:
                    history.pop(0)

                if to == "*" or to == "all":
                    await broadcast(msg)
                else:
                    # Private Nachricht + Kopie an Absender
                    sent = await send_to(to, msg)
                    await ws.send(json.dumps(msg, ensure_ascii=False))  # Echo an Absender
                    if not sent:
                        await ws.send(json.dumps({
                            "type": "error", "text": f"Client '{to}' nicht online",
                            "ts": int(time.time() * 1000)
                        }, ensure_ascii=False))

            elif t == "list":
                await ws.send(json.dumps({
                    "type": "list",
                    "clients": {n: info["role"] for n, info in clients.items()},
                    "ts": int(time.time() * 1000)
                }, ensure_ascii=False))

            elif t == "history":
                limit = min(int(data.get("limit", 50)), HISTORY_LIMIT)
                await ws.send(json.dumps({
                    "type": "history",
                    "messages": history[-limit:],
                    "ts": int(time.time() * 1000)
                }, ensure_ascii=False))

            elif t == "ping":
                await ws.send(json.dumps({"type": "pong", "ts": int(time.time() * 1000)}, ensure_ascii=False))

            else:
                await ws.send(json.dumps({"type": "error", "text": f"Unbekannter Typ: {t}"}, ensure_ascii=False))

    except ConnectionClosed:
        pass
    finally:
        if name and name in clients:
            del clients[name]
            await broadcast({
                "type": "system", "text": f"{name} hat den Chat verlassen",
                "ts": int(time.time() * 1000)
            })
            print(f"[CHAT] {name} getrennt. Gesamt: {len(clients)}")

async def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="0.0.0.0")
    parser.add_argument("--port", type=int, default=8765)
    args = parser.parse_args()

    print(f"🚀 Agent Chat Server läuft auf ws://{args.host}:{args.port}")
    print(f"   Verbinde dich mit einem WebSocket-Client.")
    print(f"   Drücke Strg+C zum Beenden.\n")

    async with serve(handler, args.host, args.port):
        await asyncio.Future()  # läuft ewig

if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        print("\n🛑 Server gestoppt.")