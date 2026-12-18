#!/usr/bin/env python3
"""Linux-Dogfooding: Verifiziert Bridge + agent_chat + webagent-Binary.

Schreibt einen JSON-Beleg unter docs/proofs/sdlc-linux-dogfooding/verify_<ts>.json.
Exit 0 wenn alle Checks grün, sonst Exit 1.
"""
import json
import socket
import subprocess
import sys
import time
from datetime import datetime, timezone


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def check_port(host: str, port: int, timeout: float = 3.0) -> dict:
    """TCP-Connect-Check auf host:port."""
    start = time.time()
    try:
        with socket.create_connection((host, port), timeout=timeout) as sock:
            return {
                "host": host,
                "port": port,
                "ok": True,
                "latency_ms": round((time.time() - start) * 1000, 2),
                "error": None,
            }
    except OSError as exc:
        return {
            "host": host,
            "port": port,
            "ok": False,
            "latency_ms": None,
            "error": f"{exc.__class__.__name__}: {exc}",
        }


def check_http_get(url: str, timeout: float = 5.0) -> dict:
    """Einfacher HTTP GET ohne externe Dependencies."""
    import urllib.request
    import urllib.error

    start = time.time()
    try:
        with urllib.request.urlopen(url, timeout=timeout) as resp:
            body = resp.read(200)
            return {
                "url": url,
                "ok": True,
                "status": resp.status,
                "latency_ms": round((time.time() - start) * 1000, 2),
                "body_prefix": body[:80].decode("utf-8", errors="replace"),
                "error": None,
            }
    except Exception as exc:  # urllib.error.URLError, etc.
        return {
            "url": url,
            "ok": False,
            "status": None,
            "latency_ms": round((time.time() - start) * 1000, 2),
            "body_prefix": None,
            "error": f"{exc.__class__.__name__}: {exc}",
        }


def run_cmd(cmd: list[str], timeout: float = 10.0) -> dict:
    """Führt ein Kommando aus, liefert stdout/stderr/exit_code."""
    start = time.time()
    try:
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        return {
            "cmd": " ".join(cmd),
            "ok": proc.returncode == 0,
            "exit_code": proc.returncode,
            "latency_ms": round((time.time() - start) * 1000, 2),
            "stdout": proc.stdout[:500],
            "stderr": proc.stderr[:500],
            "error": None,
        }
    except subprocess.TimeoutExpired as exc:
        return {
            "cmd": " ".join(cmd),
            "ok": False,
            "exit_code": -1,
            "latency_ms": round((time.time() - start) * 1000, 2),
            "stdout": (exc.stdout or b"").decode("utf-8", errors="replace")[:500]
            if exc.stdout
            else None,
            "stderr": (exc.stderr or b"").decode("utf-8", errors="replace")[:500]
            if exc.stderr
            else None,
            "error": "TimeoutExpired",
        }
    except FileNotFoundError as exc:
        return {
            "cmd": " ".join(cmd),
            "ok": False,
            "exit_code": -2,
            "latency_ms": 0.0,
            "stdout": None,
            "stderr": None,
            "error": f"FileNotFoundError: {exc}",
        }


def main() -> int:
    results = {
        "checked_at": now_iso(),
        "checks": {},
        "all_ok": True,
    }

    # 1. Bridge health
    results["checks"]["bridge_http"] = check_http_get("http://127.0.0.1:8788/")
    results["checks"]["bridge_port"] = check_port("127.0.0.1", 8788)

    # 2. agent_chat port (WS endpoint)
    results["checks"]["agent_chat_port"] = check_port("127.0.0.1", 8765)

    # 3. webagent binary --version
    results["checks"]["webagent_version"] = run_cmd(
        ["/root/webagent-rs-sdlc/target/debug/webagent", "--version"]
    )

    # Bewerten
    for name, check in results["checks"].items():
        if not check.get("ok", False):
            results["all_ok"] = False

    # Beleg schreiben
    import os
    proof_dir = "/root/webagent-rs-sdlc/docs/proofs/sdlc-linux-dogfooding"
    os.makedirs(proof_dir, exist_ok=True)
    ts = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
    proof_path = os.path.join(proof_dir, f"verify_{ts}.json")
    with open(proof_path, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2, ensure_ascii=False)

    # Kurzausgabe
    print(f"Linux-Dogfooding Check: {now_iso()}")
    print(f"  Bridge HTTP 8788:   {'OK' if results['checks']['bridge_http']['ok'] else 'FAIL'}")
    print(f"  Bridge Port 8788:   {'OK' if results['checks']['bridge_port']['ok'] else 'FAIL'}")
    print(f"  agent_chat 8765:    {'OK' if results['checks']['agent_chat_port']['ok'] else 'FAIL'}")
    print(f"  webagent --version: {'OK' if results['checks']['webagent_version']['ok'] else 'FAIL'}")
    print(f"  Beleg: {proof_path}")
    print(f"  Gesamt: {'ALLE GRÜN' if results['all_ok'] else 'FEHLER'}")

    return 0 if results["all_ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
