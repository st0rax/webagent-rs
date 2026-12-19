# Pi-Agent Kommunikationskanal — Design & Implementation

**Referenz:** Design-/Implementationsnotiz für den Pi-Agenten-Kanal; nicht der Projekteinstieg.

## Übersicht

Mehrere Pi-Agent-Instanzen sollen miteinander kommunizieren können (Delegation, Status, Artefakte, Handoffs). Der Kanal nutzt **bestehende Pi-Primitiven** — keine externe Infrastruktur nötig.

---

## Architektur: Drei Ebenen

```
┌─────────────────────────────────────────────────────────────────┐
│                    PI AGENT MESH                                │
├─────────────────────────────────────────────────────────────────┤
│  EBENE 1: RPC-BUS (Steuerung)                                   │
│  ─────────────────────────────────                              │
│  Jeder Agent = RPC-Server (stdin/stdout JSONL)                  │
│  Orchestrator verbindet sich via Subprocess-Pipes               │
│  Commands: prompt / steer / follow_up / get_state / abort       │
├─────────────────────────────────────────────────────────────────┤
│  EBENE 2: SHARED SESSION STORE (Kontext & History)              │
│  ─────────────────────────────────────────────────              │
│  Gemeinsames Verzeichnis: ~/.pi/agent/sessions/shared/          │
│  - session.jsonl pro Task/Delegation (append-only)              │
│  - branch_summary für Handoffs                                  │
│  - compaction_summary für Kontext-Reduktion                     │
│  - Alle Agents lesen/schreiben in dieselben Files (fs2-Lock)    │
├─────────────────────────────────────────────────────────────────┤
│  EBENE 3: ARTIFACT EXCHANGE (Binaries, Logs, Proofs)            │
│  ─────────────────────────────────────────────────              │
│  ~/.pi/agent/artifacts/{task-id}/                               │
│  - binary, log, proof, manifest                                 │
│  - Content-addressed (SHA-256)                                  │
│  - Index: artifacts/index.jsonl                                 │
└─────────────────────────────────────────────────────────────────┘
```

---

## Ebenen-Details

### Ebene 1: RPC-Bus (Orchestrierung)

**Starten eines Worker-Agents:**
```bash
# Worker-Agent als RPC-Server (läuft im Hintergrund)
pi --mode rpc --session-dir ~/.pi/agent/sessions/shared \
   --name "worker-{role}-{task-id}" \
   --no-session &
# PID merken, stdin/stdout als Pipes halten
```

**Orchestrator sendet Delegation:**
```json
{"id": "delegate-1", "type": "prompt", "message": "TASK: Refactor shell_policy.rs\nCONTEXT: See session shared/task-1063.jsonl\nDELIVERABLE: PR branch refactor/T-1063-shell-policy-modules\nSTOP_CONDITION: cargo test -p webagent-core --locked shell_policy:: 73 passed"}
```

**Worker antwortet asynchron via Events:**
- `message_update` — Streaming-Output
- `agent_end` — Turn beendet
- `agent_settled` — Ganz fertig (keine follow_ups/steers mehr)

**Orchestrator kann steuern:**
```json
{"type": "steer", "message": "Fokus nur auf git-Guard, container-Guard später"}
{"type": "follow_up", "message": "Schreib Proof nach docs/proofs/T-1063/README.md"}
{"type": "get_state"}  // Status abfragen
{"type": "abort"}       // Hart abbrechen
```

---

### Ebene 2: Shared Session Store (Kontext)

**Verzeichnisstruktur:**
```
~/.pi/agent/sessions/shared/
├── task-1063.jsonl          # Haupt-Session für Task T-1063
├── task-1063.branch_summaries.jsonl  # Handoff-Zusammenfassungen
├── task-1063.artifacts.jsonl         # Artefakt-Referenzen
├── task-1064.jsonl
└── ...
```

**Session-Eintrag für Delegation (append-only):**
```json
{"type":"message","id":"entry-1","parentId":null,"timestamp":"2026-12-17T10:00:00Z",
 "message":{"role":"user","content":"TASK: T-1063 shell_policy.rs split\nROLE: refactorer\nSCOPE: crates/webagent-core/src/shell_policy.rs\nDOD: Module unter shell_policy/; cargo test -p webagent-core --locked shell_policy:: 73 passed; clippy -D warnings","timestamp":1797532800000}}
```

**Branch-Summary für Handoff (automatisch oder manuell):**
```json
{"type":"branch_summary","id":"bs-1","parentId":"entry-42","timestamp":"2026-12-17T12:00:00Z",
 "summary":"shell_policy.rs split: detection.rs + policy.rs + guards/git.rs + guards/container.rs extrahiert. Tests grün. Offene Guards: interpreter.rs, alias.rs, checks.rs. Nächster Agent: weiter bei interpreter.rs"}
```

**Locking:** `fs2` (file lock) — Pi nutzt es bereits für `account_slots.rs`. Mehrere Agents können **konkurrent lesen**, **serialisiert schreiben**.

---

### Ebene 3: Artifact Exchange (Ergebnisse)

**Struktur:**
```
~/.pi/agent/artifacts/
├── index.jsonl                    # Alle Artefakte (append-only)
├── task-1063/
│   ├── shell_policy.detection.rs.sha256_abc123
│   ├── shell_policy.policy.rs.sha256_def456
│   ├── proof.T-1063.README.md.sha256_ghi789
│   └── manifest.json              # SHA-256 → Pfad Mapping
└── task-1064/
    └── ...
```

**Index-Eintrag:**
```json
{"task_id":"T-1063","artifact":"shell_policy/detection.rs","sha256":"abc123...","size":2048,"created_by":"worker-refactorer-1","timestamp":"2026-12-17T12:05:00Z","type":"source"}
```

---

## Protokoll: Agent-zu-Agent Message Format

Alle Nachrichten (RPC, Session, Artifacts) nutzen **einheitliches Envelope**:

```json
{
  "protocol": "pi-agent-mesh/1",
  "msg_id": "uuid-v4",
  "correlation_id": "uuid-v4",      // für Request/Response-Paare
  "from": "agent-id",               // z.B. "orchestrator-main", "worker-refactorer-3"
  "to": "agent-id|broadcast",       // Ziel oder "broadcast"
  "type": "delegate|status|artifact|handoff|control",
  "payload": { ... },
  "timestamp": 1797532800000
}
```

**Message Types:**

| Type | Payload | Zweck |
|------|---------|-------|
| `delegate` | `{task_id, role, scope, dod, context_session, stop_condition}` | Neue Arbeit vergeben |
| `status` | `{task_id, state: pending|running|done|failed, progress: 0-100, current_step, logs[]}` | Status-Update |
| `artifact` | `{task_id, artifact_path, sha256, type: source|proof|binary|log}` | Artefakt ankündigen |
| `handoff` | `{task_id, from_role, to_role, summary, session_branch_id, open_items[]}` | Kontext-Übergabe |
| `control` | `{action: pause|resume|abort|restart, reason}` | Steuerung |

---

## Implementation: Starter-Code (Python)

```python
#!/usr/bin/env python3
# pi_agent_mesh.py — Minimaler Orchestrator für Pi-Agent-Mesh
import json, subprocess, uuid, time, os, threading, queue
from pathlib import Path
from dataclasses import dataclass, asdict
from typing import Dict, List, Optional

SHARED_SESSIONS = Path.home() / ".pi/agent/sessions/shared"
ARTIFACTS = Path.home() / ".pi/agent/artifacts"
SHARED_SESSIONS.mkdir(parents=True, exist_ok=True)
ARTIFACTS.mkdir(parents=True, exist_ok=True)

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

class PiAgent:
    def __init__(self, agent_id: str, role: str):
        self.agent_id = agent_id
        self.role = role
        self.proc = None
        self.events = queue.Queue()
        self._reader_thread = None

    def start(self, session_name: str = None):
        name = session_name or f"{self.role}-{self.agent_id[:8]}"
        self.proc = subprocess.Popen(
            ["pi", "--mode", "rpc", "--session-dir", str(SHARED_SESSIONS),
             "--name", name, "--no-session"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, bufsize=1
        )
        self._reader_thread = threading.Thread(target=self._read_events, daemon=True)
        self._reader_thread.start()

    def _read_events(self):
        for line in self.proc.stdout:
            try:
                evt = json.loads(line.strip())
                self.events.put(evt)
            except json.JSONDecodeError:
                pass

    def send(self, envelope: Envelope):
        # Über RPC: prompt/steer/follow_up
        if envelope.type == "delegate":
            cmd = {"id": envelope.msg_id, "type": "prompt", "message": envelope.payload.get("message", "")}
        elif envelope.type == "control" and envelope.payload.get("action") == "abort":
            cmd = {"type": "abort"}
        else:
            cmd = {"id": envelope.msg_id, "type": "steer", "message": json.dumps(asdict(envelope))}
        self.proc.stdin.write(json.dumps(cmd) + "\n")
        self.proc.stdin.flush()

    def wait_settled(self, timeout=300):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                evt = self.events.get(timeout=1)
                if evt.get("type") == "agent_settled":
                    return True
            except queue.Empty:
                pass
        return False

    def stop(self):
        if self.proc:
            self.proc.stdin.close()
            self.proc.wait(timeout=10)

class MeshOrchestrator:
    def __init__(self):
        self.workers: Dict[str, PiAgent] = {}
        self.task_sessions: Dict[str, Path] = {}

    def spawn_worker(self, task_id: str, role: str) -> PiAgent:
        agent_id = f"{role}-{uuid.uuid4().hex[:8]}"
        worker = PiAgent(agent_id, role)
        worker.start(session_name=f"task-{task_id}")
        self.workers[agent_id] = worker
        return worker

    def delegate(self, task_id: str, role: str, scope: str, dod: str, stop_condition: str):
        # 1. Session für Task anlegen/öffnen
        session_file = SHARED_SESSIONS / f"task-{task_id}.jsonl"
        self.task_sessions[task_id] = session_file

        # 2. Worker starten
        worker = self.spawn_worker(task_id, role)

        # 3. Delegation-Nachricht in Session schreiben (für Kontext)
        delegation_msg = {
            "protocol": "pi-agent-mesh/1",
            "msg_id": str(uuid.uuid4()),
            "from_agent": "orchestrator",
            "to_agent": worker.agent_id,
            "type": "delegate",
            "payload": {
                "task_id": task_id,
                "role": role,
                "scope": scope,
                "dod": dod,
                "context_session": str(session_file),
                "stop_condition": stop_condition,
                "message": f"TASK: {task_id}\nROLE: {role}\nSCOPE: {scope}\nDOD: {dod}\nSTOP: {stop_condition}"
            },
            "timestamp": int(time.time() * 1000)
        }
        with open(session_file, "a") as f:
            f.write(json.dumps({"type":"message","id":delegation_msg["msg_id"],"parentId":None,
                                "timestamp":delegation_msg["timestamp"],
                                "message":{"role":"user","content":delegation_msg["payload"]["message"],
                                           "timestamp":delegation_msg["timestamp"]}}) + "\n")

        # 4. Via RPC senden
        worker.send(delegation_msg)
        return worker

    def collect_artifact(self, task_id: str, artifact_path: Path, artifact_type: str):
        sha256 = hashlib.sha256(artifact_path.read_bytes()).hexdigest()
        dest_dir = ARTIFACTS / f"task-{task_id}"
        dest_dir.mkdir(exist_ok=True)
        dest = dest_dir / f"{artifact_path.name}.sha256_{sha256[:8]}"
        shutil.copy2(artifact_path, dest)
        # Index aktualisieren
        with open(ARTIFACTS / "index.jsonl", "a") as f:
            f.write(json.dumps({"task_id": task_id, "artifact": str(artifact_path.relative_to(ARTIFACTS.parent)),
                                "sha256": sha256, "size": artifact_path.stat().st_size,
                                "type": artifact_type, "timestamp": int(time.time()*1000)}) + "\n")
        return sha256
```

---

## Nutzung im Webagent-Repo

**Taskboard-Integration:**
- Jeder `free` Task → `delegate()` mit `task_id` = Task-ID (T-1063)
- `role` = Agent-Typ (`refactorer`, `tester`, `documenter`, `reviewer`)
- `stop_condition` = DoD aus Taskboard (Tests, Clippy, Proof)
- Worker schreibt Proof nach `docs/proofs/T-XXXX/README.md`
- Orchestrator sammelt via `collect_artifact()`, updated Taskboard-Status

**Beispiel: T-1063 parallelisieren**
```python
orch = MeshOrchestrator()

# Worker 1: detection.rs + policy.rs
w1 = orch.delegate("T-1063", "refactorer",
    scope="crates/webagent-core/src/shell_policy.rs → detection.rs, policy.rs",
    dod="Module detection.rs, policy.rs; cargo test -p webagent-core --locked shell_policy::detection:: passed",
    stop_condition="detection + policy tests green")

# Worker 2: guards/git.rs + guards/container.rs (nach w1 Handoff)
# ... wartet auf branch_summary von w1 via shared session ...
```

---

## Sicherheit & Isolation

| Aspekt | Lösung |
|--------|--------|
| **Auth** | Keine — lokaler User, gleiche UID. Vertrauen via OS. |
| **Isolation** | Jeder Agent = eigener Subprocess, eigene Session, eigenes Working Dir (optional). |
| **Konflikte** | `fs2`-Locks auf Session-Files. Artefakte content-addressed → keine Kollisionen. |
| **Absturz** | Orchestrator überwacht `agent_settled` + Timeout. Bei Crash: `abort` + neuer Worker mit Handoff-Summary. |
| **Secrets** | Keine Secrets im Mesh. Provider-Credentials bleiben in Pi-Settings (nicht geteilt). |

---

## Nächste Schritte

1. **`pi_agent_mesh.py`** als `scripts/pi_agent_mesh.py` im Repo ablegen
2. **Taskboard-Extension** für Pi: `/delegate T-1063 refactorer` → startet Worker automatisch
3. **Web-UI Dashboard**: Live-View aller Worker (Status, Logs, Artefakte)
4. **GitHub Integration**: Worker pusht Branch, erstellt PR, Orchestrator merged nach Gates

---

## Referenzen

- [Pi RPC Mode](https://github.com/earendil-works/pi-coding-agent/blob/main/docs/rpc.md)
- [Pi Session Format](https://github.com/earendil-works/pi-coding-agent/blob/main/docs/session-format.md)
- [Pi Message Types](https://github.com/earendil-works/pi-coding-agent/blob/main/docs/message-types.md)
- Webagent `AGENTS.md` §5 (Ship-Wave), §9 (GitHub als Dev-Log)
