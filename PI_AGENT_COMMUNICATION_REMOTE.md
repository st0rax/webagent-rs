# Pi-Agent Remote Communication — 192.168.8.107 & Beyond

**Referenz:** Remote-Kommunikationsdesign; nicht der Projekteinstieg.

## Problem

Lokales Mesh funktioniert via **stdin/stdout Pipes** (Subprocess). Remote-Agent auf `192.168.8.107` braucht **Network-Transport**.

---

## Option 1: SSH Tunnel (Einfach, sofort nutzbar)

Pi RPC auf Remote-Maschine starten, stdin/stdout über SSH tunneln.

### Auf Remote (192.168.8.107):
```bash
# Pi RPC Server starten (läuft im Hintergrund, hält stdin/stdout offen)
pi --mode rpc --session-dir ~/.pi/agent/sessions/shared \
   --name "remote-worker-{task-id}" \
   --no-session
```

### Auf Local (Orchestrator):
```bash
# SSH Tunnel + socat für bidirektionale JSONL-Pipes
ssh -tt user@192.168.8.107 "pi --mode rpc --session-dir ~/.pi/agent/sessions/shared --name remote-worker-T-1063 --no-session" \
  | socat -u STDIN PIPE:/tmp/pi-rpc-in -u PIPE:/tmp/pi-rpc-out STDOUT
```

**Besser: `ssh -t` mit `ProxyCommand` in Pi-Config** — aber Pi hat keinen nativen TCP-Mode.

### Praktischer Workaround: `ssh` + `named pipes`
```bash
# Local: Named Pipes anlegen
mkfifo /tmp/pi-remote-in /tmp/pi-remote-out

# SSH verbindet Remote stdin/stdout mit Local Pipes
ssh user@192.168.8.107 \
  "cat > /tmp/pi-remote-in" < /tmp/pi-remote-out &
ssh user@192.168.8.107 \
  "cat /tmp/pi-remote-out" > /tmp/pi-remote-in &

# Local Orchestrator schreibt nach /tmp/pi-remote-in, liest von /tmp/pi-remote-out
```

---

## Option 2: WebSocket Proxy (Sauber, für Dauerbetrieb)

**Architektur:**
```
Local Orchestrator          Remote (192.168.8.107)
┌─────────────────┐         ┌─────────────────┐
│ Python Client   │◄──WS──►│ ws-proxy.py     │◄──stdio──► pi --mode rpc
│ (websockets)    │         │ (aiohttp/ws)    │
└─────────────────┘         └─────────────────┘
```

### Remote: `ws_proxy.py`
```python
#!/usr/bin/env python3
# ws_proxy.py — WebSocket ↔ stdin/stdout Bridge für Pi RPC
import asyncio, json, websockets, subprocess, sys, os

async def ws_handler(ws, path):
    # Pi RPC Subprocess starten
    proc = await asyncio.create_subprocess_exec(
        "pi", "--mode", "rpc", "--no-session",
        "--session-dir", os.path.expanduser("~/.pi/agent/sessions/shared"),
        "--name", f"remote-{os.getpid()}",
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.PIPE,
    )

    async def ws_to_stdin():
        async for msg in ws:
            proc.stdin.write((msg + "\n").encode())
            await proc.stdin.drain()

    async def stdout_to_ws():
        async for line in proc.stdout:
            await ws.send(line.decode().rstrip("\n"))

    await asyncio.gather(ws_to_stdin(), stdout_to_ws())
    proc.terminate()

async def main():
    async with websockets.serve(ws_handler, "0.0.0.0", 8765):
        await asyncio.Future()  # run forever

asyncio.run(main())
```

**Starten auf 192.168.8.107:**
```bash
python3 ws_proxy.py &
```

### Local: `mesh_client.py` (erweitert)
```python
import asyncio, json, websockets, uuid, time
from dataclasses import dataclass, asdict

@dataclass
class Envelope:
    protocol: str = "pi-agent-mesh/1"
    msg_id: str = ""
    correlation_id: str = ""
    from_agent: str = ""
    to_agent: str = ""
    type: str = ""
    payload: dict = None
    timestamp: int = 0
    def __post_init__(self):
        self.msg_id = self.msg_id or str(uuid.uuid4())
        self.correlation_id = self.correlation_id or self.msg_id
        self.timestamp = int(time.time() * 1000)

class RemotePiAgent:
    def __init__(self, agent_id: str, ws_url: str = "ws://192.168.8.107:8765"):
        self.agent_id = agent_id
        self.ws_url = ws_url
        self.ws = None
        self.events = asyncio.Queue()
        self._task = None

    async def connect(self):
        self.ws = await websockets.connect(self.ws_url)
        self._task = asyncio.create_task(self._read_loop())

    async def _read_loop(self):
        async for msg in self.ws:
            await self.events.put(json.loads(msg))

    async def send(self, envelope: Envelope):
        # Über RPC prompt/steer wrappen
        if envelope.type == "delegate":
            cmd = {"id": envelope.msg_id, "type": "prompt", "message": envelope.payload["message"]}
        elif envelope.type == "control" and envelope.payload.get("action") == "abort":
            cmd = {"type": "abort"}
        else:
            cmd = {"id": envelope.msg_id, "type": "steer", "message": json.dumps(asdict(envelope))}
        await self.ws.send(json.dumps(cmd))

    async def wait_settled(self, timeout=300):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                evt = await asyncio.wait_for(self.events.get(), timeout=1)
                if evt.get("type") == "agent_settled":
                    return True
            except asyncio.TimeoutError:
                pass
        return False

    async def close(self):
        if self._task:
            self._task.cancel()
        if self.ws:
            await self.ws.close()

# Nutzung
async def main():
    agent = RemotePiAgent("orchestrator-local")
    await agent.connect()

    delegate_msg = Envelope(
        from_agent="orchestrator-local",
        to_agent="remote-worker",
        type="delegate",
        payload={
            "task_id": "T-1063",
            "role": "refactorer",
            "scope": "crates/webagent-core/src/shell_policy.rs",
            "dod": "Module detection.rs, policy.rs; tests green",
            "stop_condition": "cargo test -p webagent-core --locked shell_policy:: 73 passed"
        }
    )
    await agent.send(delegate_msg)
    await agent.wait_settled()
    await agent.close()

asyncio.run(main())
```

---

## Option 3: Session-Sharing via GitHub/Gist (Async, fire-and-forget)

Pi kann Sessions exportieren (`/export` oder `export_html` RPC) und via **GitHub Gist** oder **Radius Artifact** teilen. Remote-Agent imported Session (`/import` oder `--session <file>`).

### Workflow:
```bash
# Local: Session exportieren
pi --mode rpc --session-dir ~/.pi/agent/sessions/shared \
   -c '{"type": "export_html", "outputPath": "/tmp/task-1063-session.html"}'

# Via scp/rsync/syncthing auf Remote kopieren
scp /tmp/task-1063-session.html user@192.168.8.107:~/.pi/agent/sessions/shared/task-1063-imported.html

# Remote: Importieren und weiterarbeiten
pi --mode rpc --session ~/.pi/agent/sessions/shared/task-1063-imported.html --no-session
```

**Vorteil:** Keine dauerhafte Verbindung nötig. **Nachteil:** Kein Echtzeit-Streaming, nur Handoff.

---

## Option 4: Tailscale / WireGuard + Option 1 oder 2

Wenn `192.168.8.107` nicht im gleichen LAN: **Tailscale** (einfach, NAT-Traversal) oder **WireGuard** (performanter).

```bash
# Tailscale auf beiden Maschinen
tailscale up

# Dann Option 1 (SSH) oder Option 2 (WS) über Tailscale-IP (100.x.y.z)
```

---

## Empfehlung für dein Setup

| Szenario | Empfehlung |
|----------|------------|
| **Schnell testen** | Option 1 (SSH + named pipes) — 5 Min Setup |
| **Dauerhaft, mehrere Worker** | Option 2 (WebSocket Proxy) — sauber, skalierbar |
| **Fire-and-forget Handoffs** | Option 3 (Session Export/Import) |
| **Über Internet / verschiedene Netze** | Option 4 (Tailscale) + Option 2 |

---

## Integriert in `pi_agent_mesh.py`

Erweitere die `PiAgent` Klasse um `transport: "local" | "ssh" | "ws"` :

```python
class PiAgent:
    def __init__(self, agent_id: str, role: str, transport: str = "local", remote_host: str = None):
        self.transport = transport
        self.remote_host = remote_host
        ...

    def start(self, session_name: str = None):
        if self.transport == "local":
            # subprocess.Popen wie gehabt
        elif self.transport == "ssh":
            # ssh -t remote_host "pi --mode rpc ..." mit Pipes
        elif self.transport == "ws":
            # websockets.connect(f"ws://{self.remote_host}:8765")
```

Dann im Orchestrator:
```python
# Remote Worker auf 192.168.8.107
worker = orch.spawn_worker("T-1063", "refactorer", transport="ws", remote_host="192.168.8.107")
orch.delegate("T-1063", "refactorer", ..., worker=worker)
```

---

## Sicherheitshinweis

| Transport | Auth | Encryption |
|-----------|------|------------|
| SSH | SSH-Keys / Password | SSH (AES-GCM/ChaCha20) |
| WebSocket | **Keine** (Token/Header nachrüsten!) | **Nein** (wss:// mit TLS nachrüsten!) |
| Tailscale + WS | Tailscale (Machine-Key) | WireGuard (Curve25519) |

**Für Produktion:** WebSocket über **Tailscale** (100.x.y.z) oder **wss://** mit Certs. Nie unverschlüsseltes WS über LAN ohne Vertrauen.

---

## Nächster Schritt

1. `ws_proxy.py` auf `192.168.8.107` deployen (`systemd` service)
2. `mesh_client.py` lokal nutzen
3. Taskboard-Extension `/remote-delegate T-1063 refactorer @192.168.8.107` bauen

Willst du das `ws_proxy.py` + systemd-Unit File fertig gemacht haben?
