**Referenz.** Beleg: Ankh-Dogfood-Lauf 2026-12-09 (mistral, `ask --headless`) — Reinkarnations-Test nach `ankh.md`.

# Beleg: Ankh-Dogfood-Lauf 2026-12-09 (mistral, ask --headless)

Ziel: Test des Reinkarnations-Mechanismus (`ankh.md` in `Desktop\spielewiese`):
Ein Brain (mistral) startet als Nachfolger eines erschöpften Brains (claude)
und arbeitet die Übergabe (`uebergabe-fehlerbild-33.md`) weiter.

## Run

- Befehl: `webagent.exe ask --brain mistral --headless --max-cycles 40`
  (cwd: `Desktop\spielewiese\webagent-rs`), PID 45244, gestartet 08:54:52,
  Ende ~09:05 mit `status=wall_timeout` nach 9 Cycles.
- Session-Log: `%LOCALAPPDATA%\webagent\data\logs\sessions\20261209-085452-ask-mistral-45244.{log,jsonl}`
- stdout/stderr: `%LOCALAPPDATA%\Temp\ankh-dogfood-mistral.{out,err}.txt`

## Ergebnis (geprüft)

- **Ankh gelesen und befolgt:** mistral las `ankh.md` + `uebergabe-fehlerbild-33.md`
  und arbeitete auf Branch `fix/ensure-ready-wake-renderer` weiter (Claudes
  uncommittete Fixes in `backend.rs`/`surface.rs`).
- **Beleg Fix:** `cargo +stable-x86_64-pc-windows-gnu test -p webagent-transport --lib`
  (CARGO_TARGET_DIR im Temp) → **284 passed, 0 failed, exit 0**.
  `cargo clippy -p webagent-transport --all-targets -- -D warnings` → exit 0.
  (Vollständiger `cargo check --features tui,webview` lokal nicht möglich:
  `ring` braucht einen echten C-Compiler; die rustup-self-contained-`gcc.exe`
  ist nur ein Linker-Treiber ohne `cc1`. CI deckt den vollen Build ab.)
- **Positiv:** Headless-Session sofort `Ready` (08:54:56, kein Kaltstart-Stall),
  keine Composer/Sendefehler (anders als die ChatGPT-Nachfolgerläufe),
  keine Secrets ausgegeben.

## Stolperer (in `ankh.md` dokumentiert)

1. **Doppel-Pfad:** Task nannte `webagent-rs\uebergabe-...`, cwd war aber schon
   der Klon → `PathNotFound` auf `webagent-rs\webagent-rs\...`. Workaround:
   relative Pfade. → ankh.md ergänzt.
2. **Ab ~08:57 `timeout_unstable`** — Brain wurde gegen Ende träge.
3. **`status=wall_timeout` nach 9 Cycles** → Beleg-Ordner und Tagebuch-Eintrag
   des Runs wurden nicht mehr geschrieben. → ankh.md ergänzt: *Beleg + Tagebuch
   früh schreiben, nicht erst am Ende.* Dieser Beleg wurde nachträglich vom
   Integrator (opencode) aus den Logs rekonstruiert.

## Nebenbefund (GFX)

Chromium loggt beim Shutdown
`ERROR:ui\gfx\win\window_impl.cc:172 Failed to unregister class Chrome_WidgetWin_0 ... Error=1412`
— Kategorie WebView2/GFX-Fensterfehler (iGPU), passt zu `video_gfx_bug.jpg`.
Wird nicht vom App-Code verursacht.
