#!/usr/bin/env python3
"""
Agent Chat Client Library — programmatischer Zugriff für Agenten.

Beispiel:

    from chat_client_lib import ChatClient

    async def main():
        client = ChatClient("pi-worker", role="agent", server="ws://192.168.8.107:8765")
        await client.connect()

        # Nachricht senden
        await client.send_text("Hallo von pi!", to="menschlich")

        # Auf Nachrichten reagieren
        @client.on_message
        async def on_msg(msg):
            print(f"Nachricht von {msg['from']}: {msg['text']}")

        await client.run_forever()

    asyncio.run(main())
"""
import asyncio
import json
import time
import uuid
import websockets
from typing import Callable, Dict, Any, Optional, List
from dataclasses import dataclass
from pathlib import Path
import sys

DEFAULT_SERVER = "ws://192.168.8.107:8765"


@dataclass
class ChatMessage:
    id: str
    from_name: str
    to: str
    text: str
    ts: int
    reply_to: Optional[str] = None
    type: str = "msg"


class ChatClient:
    """
    Einfacher asynchroner Chat-Client für Agenten.

    Parameter:
        name: Eindeutiger Teilnehmername
        role: Rolle (z. B. "pi", "opencode", "mensch", "agent")
        server: WebSocket-Server-URL
        token: Optionaler Auth-Token (wird auto-generiert wenn None)
        on_message: Callback für eingehende Nachrichten
        on_system: Callback für Systemnachrichten
        on_connect: Callback bei erfolgreichem Connect
        on_disconnect: Callback bei Trennung
    """

    def __init__(
        self,
        name: str,
        role: str = "agent",
        server: str = DEFAULT_SERVER,
        token: Optional[str] = None,
        on_message: Optional[Callable[[dict], Any]] = None,
        on_system: Optional[Callable[[dict], Any]] = None,
        on_connect: Optional[Callable[[], Any]] = None,
        on_disconnect: Optional[Callable[[], Any]] = None,
    ):
        self.name = name
        self.role = role
        self.server = server
        self.token = token
        self._ws = None
        self._connected = False
        self._running = False
        self._ping_task = None
        self._recv_task = None

        self.on_message = on_message
        self.on_system = on_system
        self.on_connect = on_connect
        self.on_disconnect = on_disconnect

        self._pending_replies: Dict[str, asyncio.Future] = {}
        self._message_history: List[dict] = []

    # ── Verbindung ────────────────────────────────────────────────
    async def connect(self, timeout: float = 10.0):
        """Verbindung zum Server aufbauen und joinen."""
        self._ws = await asyncio.wait_for(
            websockets.connect(self.server, max_size=64 * 1024),
            timeout=timeout,
        )
        self._connected = True
        self._running = True

        # Join-Nachricht senden
        await self._send_raw({
            "type": "join",
            "name": self.name,
            "role": self.role,
            "token": self.token or "",
        })

        # Empfang starten
        self._recv_task = asyncio.create_task(self._recv_loop())

        # Heartbeat starten
        self._ping_task = asyncio.create_task(self._ping_loop())

        if self.on_connect:
            if asyncio.iscoroutinefunction(self.on_connect):
                await self.on_connect()
            else:
                self.on_connect()

    async def disconnect(self):
        """Verbindung sauber trennen."""
        self._running = False
        self._connected = False
        if self._ping_task:
            self._ping_task.cancel()
        if self._recv_task:
            self._recv_task.cancel()
        if self._ws:
            await self._ws.close()
        if self.on_disconnect:
            if asyncio.iscoroutinefunction(self.on_disconnect):
                await self.on_disconnect()
            else:
                self.on_disconnect()

    # ── Senden ────────────────────────────────────────────────────
    async def _send_raw(self, data: dict):
        if not self._ws or not self._connected:
            raise ConnectionError("Nicht verbunden")
        await self._ws.send(json.dumps(data, ensure_ascii=False))

    async def send_text(
        self,
        text: str,
        to: str = "*",
        reply_to: Optional[str] = None,
        wait_for_ack: bool = False,
        timeout: float = 5.0,
    ) -> str:
        """
        Textnachricht senden.

        Parameter:
            text: Nachrichtentext
            to: Empfänger ("*" für alle, Name für direkt, "#raum" für Gruppe)
            reply_to: Optional, ID der Nachricht auf die geantwortet wird
            wait_for_ack: Wenn True, auf Zustellbestätigung warten
            timeout: Timeout für wait_for_ack

        Rückgabe: Message-ID
        """
        msg_id = str(uuid.uuid4())
        await self._send_raw({
            "type": "msg",
            "to": to,
            "text": text,
            "reply_to": reply_to,
        })
        # Die Message-ID wird vom Server generiert; hier lokal zurückgeben
        # Der Server fügt seine eigene ID hinzu. Wir nutzen msg_id als lokalen Verweis.
        if wait_for_ack:
            fut = asyncio.get_event_loop().create_future()
            self._pending_replies[msg_id] = fut
            try:
                await asyncio.wait_for(fut, timeout=timeout)
            except asyncio.TimeoutError:
                self._pending_replies.pop(msg_id, None)
                raise
        return msg_id

    async def send_direct(self, to: str, text: str, **kwargs) -> str:
        """Kurzform für Direktnachricht."""
        return await self.send_text(text, to=to, **kwargs)

    async def send_broadcast(self, text: str, **kwargs) -> str:
        """Kurzform für Broadcast an alle."""
        return await self.send_text(text, to="*", **kwargs)

    async def request_history(
        self,
        limit: int = 50,
        before_ts: Optional[float] = None,
        room: Optional[str] = None,
        to_name: Optional[str] = None,
        from_name: Optional[str] = None,
    ) -> List[dict]:
        """Nachrichtenhistorie abrufen."""
        data: dict = {"type": "history", "limit": limit}
        if before_ts is not None:
            data["before"] = before_ts
        if room is not None:
            data["room"] = room
        if to_name is not None:
            data["to"] = to_name
        if from_name is not None:
            data["from"] = from_name
        await self._send_raw(data)
        # Antwort kommt asynchron über _recv_loop; hier einfach zurückgeben,
        # der Callback on_message wird mit type="history" aufgerufen.
        return []

    async def request_list(self) -> dict:
        """Liste der verbundenen Clients abrufen."""
        await self._send_raw({"type": "list"})
        return {}

    # ── Empfang ───────────────────────────────────────────────────
    async def _recv_loop(self):
        try:
            async for raw in self._ws:
                data = json.loads(raw)
                await self._process_message(data)
        except websockets.exceptions.ConnectionClosed:
            pass
        finally:
            self._connected = False
            if self._running:
                # Versuche automatischen Reconnect
                await self._reconnect()

    async def _process_message(self, data: dict):
        t = data.get("type")

        if t == "joined":
            self._message_history.append(data)
            if self.on_connect:
                if asyncio.iscoroutinefunction(self.on_connect):
                    await self.on_connect(data)
                else:
                    self.on_connect(data)
            # Offline-Nachrichten verarbeiten
            for m in data.get("offline_msgs", []):
                self._deliver_to_callback({
                    "type": "msg",
                    "id": m.get("msg_id"),
                    "from": m.get("from_name"),
                    "to": self.name,
                    "text": m.get("text"),
                    "ts": int(m.get("ts", 0) * 1000),
                })
        elif t == "msg":
            self._message_history.append(data)
            self._deliver_to_callback(data)
        elif t == "system":
            self._message_history.append(data)
            if self.on_system:
                if asyncio.iscoroutinefunction(self.on_system):
                    await self.on_system(data)
                else:
                    self.on_system(data)
        elif t == "history":
            self._message_history.extend(data.get("messages", []))
        elif t == "list":
            pass  # Wird auf Abruf verarbeitet, hier nicht weiter
        elif t == "pong":
            pass
        elif t == "error":
            print(f"[ChatClient] Fehler: {data.get('text')}", file=sys.stderr)
        elif t == "offline_msgs":
            for m in data.get("messages", []):
                self._deliver_to_callback({
                    "type": "msg",
                    "id": m.get("msg_id"),
                    "from": m.get("from_name"),
                    "to": self.name,
                    "text": m.get("text"),
                    "ts": int(m.get("ts", 0) * 1000),
                })

    def _deliver_to_callback(self, data: dict):
        if self.on_message:
            if asyncio.iscoroutinefunction(self.on_message):
                asyncio.create_task(self.on_message(data))
            else:
                self.on_message(data)

    # ── Reconnect ─────────────────────────────────────────────────
    async def _reconnect(self, max_retries: int = 10, delay: float = 5.0):
        for i in range(max_retries):
            if not self._running:
                return
            print(f"[ChatClient] Reconnect-Versuch {i + 1}/{max_retries} in {delay}s...", file=sys.stderr)
            await asyncio.sleep(delay)
            try:
                await self.connect()
                print("[ChatClient] Wieder verbunden.", file=sys.stderr)
                return
            except Exception as e:
                print(f"[ChatClient] Reconnect fehlgeschlagen: {e}", file=sys.stderr)
        print("[ChatClient] Maximale Reconnect-Versuche erreicht.", file=sys.stderr)
        self._running = False
        if self.on_disconnect:
            if asyncio.iscoroutinefunction(self.on_disconnect):
                await self.on_disconnect()
            else:
                self.on_disconnect()

    # ── Heartbeat ─────────────────────────────────────────────────
    async def _ping_loop(self):
        while self._running:
            await asyncio.sleep(20)
            if self._connected:
                try:
                    await self._send_raw({"type": "ping"})
                except Exception:
                    break

    # ── Laufwerk ──────────────────────────────────────────────────
    async def run_forever(self):
        """Läuft bis Strg+C oder disconnect()."""
        while self._running:
            await asyncio.sleep(1)

    # ── Context Manager ───────────────────────────────────────────
    async def __aenter__(self):
        await self.connect()
        return self

    async def __aexit__(self, *args):
        await self.disconnect()


# ── Einfache Sync-Wrapper für Skripte ohne asyncio ──────────────
def send_message_sync(
    name: str,
    text: str,
    to: str = "*",
    server: str = DEFAULT_SERVER,
    role: str = "script",
    token: Optional[str] = None,
):
    """Einmalige Nachricht senden und beenden (synchrone Wrapper-Funktion)."""
    async def _run():
        client = ChatClient(name, role=role, server=server, token=token)
        await client.connect()
        await client.send_text(text, to=to)
        await asyncio.sleep(0.5)  # Kurz warten auf Sendebestätigung
        await client.disconnect()

    asyncio.run(_run())


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description="Chat-Client Lib Test")
    parser.add_argument("--name", required=True)
    parser.add_argument("--role", default="test")
    parser.add_argument("--server", default=DEFAULT_SERVER)
    parser.add_argument("--msg", default="Hallo vom ChatClient Lib")
    parser.add_argument("--to", default="*")
    args = parser.parse_args()

    async def _main():
        client = ChatClient(args.name, role=args.role, server=args.server)
        await client.connect()

        @client.on_message
        async def on_msg(msg: dict):
            print(f"[{msg.get('from')}] {msg.get('text')}")

        await client.send_text(args.msg, to=args.to)
        print(f"Gesendet an {args.to}: {args.msg}")
        await asyncio.sleep(2)
        await client.disconnect()

    asyncio.run(_main())