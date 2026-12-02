**Referenz.** Continuity-/Streaming-/Cancel-Hinweis nach T-1026; Stand in `docs/CURRENT_WORK.md`.

# Continuity smoke (T-1026 Abschluss)

## Geprüft (automatisiert)

- Unit: `cargo test --lib chat_tui` → 20 passed, inkl.
  `continuity_*`, Stream-Partials, ESC-Cancel, `tool_status_*`
- Pool-Invariante unverändert: Fresh nur Erstturn/Ctrl+N, sonst Continue;
  Soft-Cancel ohne Browser-Stop
- Spielewiese Bridge nach Deploy: Streaming-SSE + OpenCode-Tool-Loop grün
  (`docs/proofs/deploy-T-1026-spielewiese-2026-12-02/`)

## Live `webagent chat` (interaktiv)

**Blocker / nicht ausgeführt:** voller interaktiver Chat-Smoke braucht ein
echtes TTY (raw mode / Alternate Screen). Agent-Shells sind oft nicht-TTY;
ein erzwungener Lauf würde die Produktiv-Brain-Session riskieren ohne
zusätzlichen Nutzen gegenüber den Unit- und Bridge-Belegen.

Empfehlung für den Eigentümer (manuell, 1–2 Minuten):

```bat
webagent chat --brain chatgpt --dry-run
webagent chat --brain chatgpt
```

Erwartung: Multi-Turn ohne neue Chat-URL bis Ctrl+N; Streaming sichtbar;
ESC bricht nur den Turn; Tool-Leiste im Dry-Run mit Phasen, live idle
(`tools: —`) solange kein Agent-Tool-Kanal anliegt.
