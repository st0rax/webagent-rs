> **Referenz** — Live-Smoke Messenger-Relay auf GitHub-Release v0.12.26.

# Live smoke — v0.12.26 messenger relay

**Date:** 2026-12-12  
**Binary:** `gh release download v0.12.26` → `webagent 0.12.26 (0973f793d)`  
**Launcher:** `webagent launcher --no-open` → `http://127.0.0.1:55781/`

## Checks

1. Embedded HTML contains `/api/agents/message` and `agents-chat` — OK  
2. `POST /api/agents/message` unknown agent → `502` + `Agent nicht gefunden` — OK  
3. **Relay turn:** `POST /api/agents` smoke-agent (task `sag ok`, brain `auto`) →  
   `POST /api/agents/message` `{"agent":"smoke-agent","text":"ping"}` → **HTTP 200**  
   `brain=chatgpt`, `reply=ok` (~23s)

## Notes

- Spielewiese desktop EXE was still `0.12.18` at smoke time; smoke used fresh GitHub asset.  
- Owner should run **[Update]** or deploy `v0.12.26` to Spielewiese for daily use.