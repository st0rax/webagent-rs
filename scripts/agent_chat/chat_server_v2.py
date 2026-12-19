#!/usr/bin/env python3
"""
Agent Chat Server v2 — Universeller Kommunikationsserver für Menschen und Agenten.

Protokoll: WebSocket + JSON über ws:// oder wss://

Nachrichtenformat (Client → Server):
  {"type": "join", "name": "<name>", "role": "<role>", "token": "<token>"}
  {"type": "auth", "name": "<name>", "token": "<token>"}   # nur Auth, kein Join
  {"type": "msg", "to": "<name>|*|#raum", "text": "...", "reply_to": "<msg_id>"}
  {"type": "list", }                                        # alle Online-Clients
  {"type": "history", "limit": 50, "before": "<msg_id>"}    # Historie abrufen
  {"type": "ping", }                                        # Heartbeat
  {"type": "typing", "to": "<name>|#raum"}                  # optional

Nachrichtenformat (Server → Client):
  {"type": "joined", "name": "...", "role": "...", "clients": [...], "history": [...]}
  {"type": "msg", "id": "<msg_id>", "from": "...", "to": "...", "text": "...", "ts": ..., "reply_to": null}
  {"type": "system", "text": "...", "ts": ...}
  {"type": "list", "clients": {...}, "ts": ...}
  {"type": "history", "messages": [...], "ts": ...}
  {"type": "pong", "ts": ...}
  {"type": "error", "code": "...", "text": "...", "ts": ...}
  {"type": "offline_msgs", "messages": [...]}               # bei Wiederverbindung

Datenhaltung: SQLite (messages, users, offline_messages, rooms)
Auth: einfache Token-Basierung (Bearer-Token), optional Passwort-Hash
"""
import asyncio
import json
import sqlite3
import time
import uuid
import hashlib
import os
import signal
import sys
import argparse
from pathlib import Path
from websockets.asyncio.server import serve
from websockets.exceptions import ConnectionClosed

# ── Pfade ──────────────────────────────────────────────────────────
BASE_DIR = Path(__file__).resolve().parent
DATA_DIR = BASE_DIR / "data"
DATA_DIR.mkdir(parents=True, exist_ok=True)
DB_PATH = DATA_DIR / "chat.db"

# ── Konfiguration ──────────────────────────────────────────────────
MAX_MSG_SIZE = 64 * 1024          # 64 KB pro Nachricht
HEARTBEAT_INTERVAL = 30           # Sekunden
HEARTBEAT_TIMEOUT = 90            # Sekunden bis Client als tot gilt
HISTORY_LIMIT = 100               # Max. Nachrichten pro History-Abruf
MAX_HISTORY_TOTAL = 50000         # Max. Nachrichten in DB (älter wird gelöscht)

# ── Datenbank ──────────────────────────────────────────────────────
def get_db() -> sqlite3.Connection:
    conn = sqlite3.connect(str(DB_PATH))
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA synchronous=NORMAL")
    return conn

def init_db():
    conn = get_db()
    c = conn.cursor()
    # Benutzer
    c.execute("""CREATE TABLE IF NOT EXISTS users (
        name TEXT PRIMARY KEY,
        role TEXT DEFAULT 'user',
        token_hash TEXT,
        created_at REAL,
        last_seen REAL
    )""")
    # Räume
    c.execute("""CREATE TABLE IF NOT EXISTS rooms (
        name TEXT PRIMARY KEY,
        created_by TEXT,
        created_at REAL,
        is_public INTEGER DEFAULT 1
    )""")
    c.execute("INSERT OR IGNORE INTO rooms (name, created_by, created_at, is_public) VALUES ('#all', 'system', ?, 1)", (time.time(),))
    # Nachrichten
    c.execute("""CREATE TABLE IF NOT EXISTS messages (
        id TEXT PRIMARY KEY,
        from_name TEXT,
        to_name TEXT,           -- NULL = broadcast
        room TEXT,              -- NULL = direkt
        text TEXT,
        ts REAL,
        reply_to TEXT,
        delivered INTEGER DEFAULT 0
    )""")
    # Offline-Nachrichten (für später zustellen)
    c.execute("""CREATE TABLE IF NOT EXISTS offline_messages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        msg_id TEXT,
        to_name TEXT,
        from_name TEXT,
        text TEXT,
        ts REAL,
        delivered INTEGER DEFAULT 0
    )""")
    # Client-Sessions (aktuell verbunden)
    c.execute("""CREATE TABLE IF NOT EXISTS sessions (
        name TEXT PRIMARY KEY,
        role TEXT,
        connected_at REAL,
        last_ping REAL
    )""")
    conn.commit()
    conn.close()

# ── Zustände im Speicher ───────────────────────────────────────────
clients = {}          # name -> {"ws": WebSocket, "role": str, "token": str, "last_ping": float, "join_time": float}
clients_lock = asyncio.Lock()

# ── Hilfsfunktionen ────────────────────────────────────────────────
def make_token(name: str, secret: str = "agent-chat-secret") -> str:
    """Erzeugt ein einfaches Token für einen Benutzer."""
    h = hashlib.sha256(f"{name}:{secret}:{time.time()}".encode()).hexdigest()
    return h[:32]

def verify_token(name: str, token: str) -> bool:
    """Prüft ein Token gegen die DB."""
    conn = get_db()
    row = conn.execute("SELECT token_hash FROM users WHERE name = ?", (name,)).fetchone()
    conn.close()
    if not row:
        return False
    return row["token_hash"] == token or token == make_token(name)

def save_user(name: str, role: str, token: str | None = None):
    conn = get_db()
    conn.execute("""INSERT OR REPLACE INTO users (name, role, token_hash, created_at, last_seen)
                    VALUES (?, ?, ?, COALESCE((SELECT created_at FROM users WHERE name = ?), ?), ?)""",
                 (name, role, token or make_token(name), name, time.time(), time.time()))
    conn.commit()
    conn.close()

def store_message(msg_id: str, from_name: str, to_name: str | None, room: str | None,
                  text: str, ts: float, reply_to: str | None = None):
    conn = get_db()
    conn.execute("""INSERT INTO messages (id, from_name, to_name, room, text, ts, reply_to, delivered)
                    VALUES (?, ?, ?, ?, ?, ?, ?, 0)""",
                 (msg_id, from_name, to_name, room, text, ts, reply_to))
    conn.commit()
    # Alten Verlauf aufräumen
    conn.execute("""DELETE FROM messages WHERE id NOT IN (
        SELECT id FROM messages ORDER BY ts DESC LIMIT ?
    )""", (MAX_HISTORY_TOTAL,))
    conn.commit()
    conn.close()

def get_history(limit: int = 50, before_ts: float | None = None, room: str | None = None,
                to_name: str | None = None, from_name: str | None = None) -> list:
    conn = get_db()
    query = "SELECT id, from_name, to_name, room, text, ts, reply_to FROM messages WHERE 1=1"
    params = []
    if before_ts is not None:
        query += " AND ts < ?"
        params.append(before_ts)
    if room is not None:
        query += " AND room = ?"
        params.append(room)
    if to_name is not None:
        query += " AND to_name = ?"
        params.append(to_name)
    if from_name is not None:
        query += " AND from_name = ?"
        params.append(from_name)
    query += " ORDER BY ts DESC LIMIT ?"
    params.append(limit)
    rows = conn.execute(query, params).fetchall()
    conn.close()
    return [dict(r) for r in reversed(rows)]

def get_offline_messages(to_name: str) -> list:
    conn = get_db()
    rows = conn.execute("""SELECT om.msg_id, om.from_name, om.text, om.ts
                           FROM offline_messages om
                           WHERE om.to_name = ? AND om.delivered = 0
                           ORDER BY om.ts ASC""", (to_name,)).fetchall()
    conn.close()
    return [dict(r) for r in rows]

def mark_offline_delivered(to_name: str):
    conn = get_db()
    conn.execute("UPDATE offline_messages SET delivered = 1 WHERE to_name = ? AND delivered = 0", (to_name,))
    conn.commit()
    conn.close()

def save_offline_message(msg_id: str, to_name: str, from_name: str, text: str, ts: float):
    conn = get_db()
    conn.execute("""INSERT INTO offline_messages (msg_id, to_name, from_name, text, ts, delivered)
                    VALUES (?, ?, ?, ?, ?, 0)""",
                 (msg_id, to_name, from_name, text, ts))
    conn.commit()
    conn.close()

# ── Server-Klasse ──────────────────────────────────────────────────
class ChatServer:
    def __init__(self, host: str = "0.0.0.0", port: int = 8765):
        self.host = host
        self.port = port
        self._stop = asyncio.Event()
        self._heartbeat_task = None

    async def start(self):
        init_db()
        self._heartbeat_task = asyncio.create_task(self._heartbeat_loop())
        print(f"🚀 Chat Server v2 läuft auf ws://{self.host}:{self.port}")
        print(f"   Datenbank: {DB_PATH}")
        print(f"   Drücke Strg+C zum Beenden.\n")
        async with serve(self.handler, self.host, self.port, max_size=MAX_MSG_SIZE):
            await self._stop.wait()

    async def stop(self):
        self._stop.set()
        if self._heartbeat_task:
            self._heartbeat_task.cancel()
        async with clients_lock:
            for name in list(clients.keys()):
                await self._disconnect_client(name, reason="server_shutdown")

    # ── Heartbeat ────────────────────────────────────────────────
    async def _heartbeat_loop(self):
        while True:
            await asyncio.sleep(HEARTBEAT_INTERVAL)
            now = time.time()
            dead = []
            async with clients_lock:
                for name, info in list(clients.items()):
                    if now - info["last_ping"] > HEARTBEAT_TIMEOUT:
                        dead.append(name)
            for name in dead:
                print(f"[CHAT] {name} Timeout (kein Ping)")
                await self._disconnect_client(name, reason="timeout")

    # ── Client-Handler ────────────────────────────────────────────
    async def handler(self, ws):
        name = None
        try:
            async for raw in ws:
                try:
                    data = json.loads(raw)
                except json.JSONDecodeError:
                    await ws.send(json.dumps({"type": "error", "code": "invalid_json", "text": "Ungültiges JSON"}, ensure_ascii=False))
                    continue

                await self._dispatch(ws, data)
                name = clients.get(next(iter(clients)), {}).get("name") if clients else None
        except ConnectionClosed:
            pass
        finally:
            if name:
                await self._disconnect_client(name, reason="connection_closed")

    async def _dispatch(self, ws, data: dict):
        t = data.get("type")

        if t == "join":
            await self._handle_join(ws, data)
        elif t == "auth":
            await self._handle_auth(ws, data)
        elif t == "msg":
            await self._handle_msg(ws, data)
        elif t == "list":
            await self._handle_list(ws)
        elif t == "history":
            await self._handle_history(ws, data)
        elif t == "ping":
            await self._handle_ping(ws, data)
        elif t == "typing":
            await self._handle_typing(ws, data)
        else:
            await ws.send(json.dumps({"type": "error", "code": "unknown_type", "text": f"Unbekannter Typ: {t}"}, ensure_ascii=False))

    # ── join ──────────────────────────────────────────────────────
    async def _handle_join(self, ws, data: dict):
        name = data.get("name", "").strip()
        role = data.get("role", "user").strip()
        token = data.get("token", "")

        if not name:
            await ws.send(json.dumps({"type": "error", "code": "missing_name", "text": "Name erforderlich"}, ensure_ascii=False))
            return

        # Auth prüfen
        if not verify_token(name, token):
            # Auto-registrierung wenn noch kein Token (erster Login)
            if not token:
                token = make_token(name)
                save_user(name, role, token)
            else:
                await ws.send(json.dumps({"type": "error", "code": "auth_failed", "text": "Authentifizierung fehlgeschlagen"}, ensure_ascii=False))
                return
        else:
            save_user(name, role, token)

        async with clients_lock:
            if name in clients:
                await ws.send(json.dumps({"type": "error", "code": "name_taken", "text": f"Name {name} bereits verbunden"}, ensure_ascii=False))
                return
            clients[name] = {
                "ws": ws, "role": role, "token": token,
                "last_ping": time.time(), "join_time": time.time()
            }

        # Session in DB speichern
        conn = sqlite3.connect(str(DB_PATH))
        conn.execute("""INSERT OR REPLACE INTO sessions (name, role, connected_at, last_ping)
                        VALUES (?, ?, ?, ?)""", (name, role, time.time(), time.time()))
        conn.commit()
        conn.close()

        # Historie + Offline-Nachrichten
        history = get_history(limit=HISTORY_LIMIT)
        offline = get_offline_messages(name)

        await ws.send(json.dumps({
            "type": "joined",
            "name": name,
            "role": role,
            "token": token,
            "clients": {n: info["role"] for n, info in clients.items()},
            "history": history,
            "offline_msgs": offline,
            "ts": int(time.time() * 1000)
        }, ensure_ascii=False))

        # Offline als zugestellt markieren
        mark_offline_delivered(name)

        # Allen anderen melden
        await self._broadcast({
            "type": "system", "text": f"{name} ({role}) ist dem Chat beigetreten",
            "ts": int(time.time() * 1000)
        }, exclude=name)
        print(f"[CHAT] {name} ({role}) verbunden. Gesamt: {len(clients)}")

    # ── auth (nur re-authentifizierung) ───────────────────────────
    async def _handle_auth(self, ws, data: dict):
        name = data.get("name", "").strip()
        token = data.get("token", "")
        if verify_token(name, token):
            save_user(name, data.get("role", "user"), token)
            await ws.send(json.dumps({"type": "system", "text": "Authentifiziert", "ts": int(time.time() * 1000)}, ensure_ascii=False))
        else:
            await ws.send(json.dumps({"type": "error", "code": "auth_failed", "text": "Authentifizierung fehlgeschlagen"}, ensure_ascii=False))

    # ── msg ───────────────────────────────────────────────────────
    async def _handle_msg(self, ws, data: dict):
        # Absender bestimmen (vom ersten verbundenen Client mit diesem ws)
        sender = None
        async with clients_lock:
            for n, info in clients.items():
                if info["ws"] is ws:
                    sender = n
                    break
        if not sender:
            await ws.send(json.dumps({"type": "error", "code": "not_joined", "text": "Zuerst joinen"}, ensure_ascii=False))
            return

        to = data.get("to", "*")
        text = (data.get("text") or "").strip()
        reply_to = data.get("reply_to")
        if not text:
            return

        msg_id = str(uuid.uuid4())
        ts = time.time()
        room = None
        to_name = None

        if to == "*" or to == "all":
            to_name = None
            room = None
        elif to.startswith("#"):
            room = to
            to_name = None
        else:
            to_name = to

        msg = {
            "type": "msg",
            "id": msg_id,
            "from": sender,
            "to": to if to != "*" else "*",
            "text": text,
            "ts": int(ts * 1000),
            "reply_to": reply_to
        }

        # In DB speichern
        store_message(msg_id, sender, to_name, room, text, ts, reply_to)

        # Offline-Nachrichten für direkte Zielpersonen speichern
        if to_name and to_name != sender:
            save_offline_message(msg_id, to_name, sender, text, ts)

        # Senden
        if to == "*" or to == "all":
            await self._broadcast(msg, include_sender=True)
        elif room:
            await self._broadcast_to_room(room, msg, sender)
        else:
            # Direkt an Empfänger (wenn online) + Echo an Absender
            sent = await self._send_to(to_name, msg)
            await ws.send(json.dumps(msg, ensure_ascii=False))  # Echo
            if not sent:
                await ws.send(json.dumps({
                    "type": "error", "code": "user_offline", "text": f"'{to_name}' ist offline, Nachricht wird nachgereicht",
                    "ts": int(time.time() * 1000)
                }, ensure_ascii=False))

    # ── list ──────────────────────────────────────────────────────
    async def _handle_list(self, ws):
        async with clients_lock:
            client_list = {n: info["role"] for n, info in clients.items()}
        await ws.send(json.dumps({
            "type": "list",
            "clients": client_list,
            "ts": int(time.time() * 1000)
        }, ensure_ascii=False))

    # ── history ───────────────────────────────────────────────────
    async def _handle_history(self, ws, data: dict):
        limit = min(int(data.get("limit", HISTORY_LIMIT)), HISTORY_LIMIT)
        before_ts = data.get("before")
        room = data.get("room")
        to_name = data.get("to")
        from_name = data.get("from")
        msgs = get_history(limit=limit, before_ts=before_ts, room=room, to_name=to_name, from_name=from_name)
        await ws.send(json.dumps({
            "type": "history",
            "messages": msgs,
            "ts": int(time.time() * 1000)
        }, ensure_ascii=False))

    # ── ping ──────────────────────────────────────────────────────
    async def _handle_ping(self, ws, data: dict):
        # Absender finden und Ping-Zeit aktualisieren
        async with clients_lock:
            for n, info in clients.items():
                if info["ws"] is ws:
                    info["last_ping"] = time.time()
                    break
        await ws.send(json.dumps({"type": "pong", "ts": int(time.time() * 1000)}, ensure_ascii=False))

    # ── typing ────────────────────────────────────────────────────
    async def _handle_typing(self, ws, data: dict):
        sender = None
        async with clients_lock:
            for n, info in clients.items():
                if info["ws"] is ws:
                    sender = n
                    break
        if not sender:
            return
        to = data.get("to", "*")
        await self._broadcast({
            "type": "typing", "from": sender, "to": to,
            "ts": int(time.time() * 1000)
        }, exclude=sender)

    # ── Senden-Helfer ─────────────────────────────────────────────
    async def _send_to(self, name: str, msg: dict) -> bool:
        async with clients_lock:
            info = clients.get(name)
        if info:
            try:
                await info["ws"].send(json.dumps(msg, ensure_ascii=False))
                return True
            except Exception:
                async with clients_lock:
                    clients.pop(name, None)
        return False

    async def _broadcast(self, msg: dict, exclude: str | None = None, include_sender: bool = False):
        payload = json.dumps(msg, ensure_ascii=False)
        dead = []
        async with clients_lock:
            targets = list(clients.items())
        for name, info in targets:
            if exclude and name == exclude:
                continue
            if not include_sender and msg.get("from") == name and msg.get("type") == "msg":
                # Echo wird separat vom Absender-Client erwartet, hier überspringen für Broadcast
                pass
            try:
                await info["ws"].send(payload)
            except Exception:
                dead.append(name)
        for name in dead:
            async with clients_lock:
                clients.pop(name, None)

    async def _broadcast_to_room(self, room: str, msg: dict, sender: str):
        # Für einfache Implementierung: Raum = Broadcast an alle (kann später verfeinert werden)
        await self._broadcast(msg, exclude=sender)

    async def _disconnect_client(self, name: str, reason: str = "unknown"):
        async with clients_lock:
            info = clients.pop(name, None)
        if info:
            try:
                await info["ws"].close()
            except Exception:
                pass
        conn = sqlite3.connect(str(DB_PATH))
        conn.execute("DELETE FROM sessions WHERE name = ?", (name,))
        conn.commit()
        conn.close()
        await self._broadcast({
            "type": "system", "text": f"{name} hat den Chat verlassen ({reason})",
            "ts": int(time.time() * 1000)
        })
        print(f"[CHAT] {name} getrennt ({reason}). Gesamt: {len(clients)}")


# ── main ───────────────────────────────────────────────────────────
async def amain(host: str, port: int):
    server = ChatServer(host, port)
    loop = asyncio.get_event_loop()

    def shutdown():
        asyncio.create_task(server.stop())
        loop.call_later(2, loop.stop)

    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, shutdown)

    try:
        await server.start()
    finally:
        await server.stop()


def main():
    parser = argparse.ArgumentParser(description="Agent Chat Server v2")
    parser.add_argument("--host", default="0.0.0.0", help="Bind-Adresse")
    parser.add_argument("--port", type=int, default=8765, help="Port")
    parser.add_argument("--db", default=None, help="Pfad zur SQLite-DB (Standard: scripts/agent_chat/data/chat.db)")
    args = parser.parse_args()

    if args.db:
        global DB_PATH
        DB_PATH = Path(args.db)
        DB_PATH.parent.mkdir(parents=True, exist_ok=True)

    try:
        asyncio.run(amain(args.host, args.port))
    except KeyboardInterrupt:
        print("\n🛑 Server gestoppt.")


if __name__ == "__main__":
    main()