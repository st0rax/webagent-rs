> **Referenz** — Live-Beleg Session-Kontext T-1062 (v0.12.28).

# Live-Smoke: Provider-Session-Kontext (v0.12.28)

**Build:** GitHub Release [v0.12.28](https://github.com/st0rax/webagent-rs/releases/tag/v0.12.28) `webagent-windows-x86_64.exe` (lokal auch `target\release` nach 0292d94+).

**Launcher:** `webagent.exe launcher --no-open` — Port aus Log.

**Coder (chatgpt), frische `coder.session.json`:**

1. `Nur merken: Codewort ist STABURL42. Antworte OK.` → HTTP 200
2. `Welches Codewort? Nur das Wort.` → Antwort **STABURL42**, `same_url=true` in `coder.session.json`

**Log-Belege:** `Session-Drift` + entweder `uebernehme post-send als Pin` (durable Fork) oder `behalte Pin (nicht durable)` in `data/logs/sessions/*-launcher-*.log`. Pre-submit muss auf der Pin-URL landen (sonst Fehler statt Landing-Fork).

**DoD:** Folgeturn ohne `new_chat`-Amnesie; persistierte URL folgt dem Thread mit der frischen Antwort (Relay).