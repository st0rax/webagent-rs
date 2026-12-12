## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/venice-login-edge-spam` → **0.12.22**
- **Fixes in dieser Welle:**
  1. Venice-Login Edge-Spam: `hold_window_open` nur Sync-DOM; engere venice-Selektoren.
  2. **Ship-Welle-Gap:** Windows-Release/`default` ohne Feature `tui` → Launcher-[run]
     stirbt sofort (`chat requires --features tui`). Ab 0.12.22: `default=[webview,tui]`,
     Release-Build `--features tui` + `scripts/assert-windows-release-features.ps1`.
  3. Launcher: Auge+Checkbox neben ↻ steuert WebView-Sichtbarkeit bei Status-Probe
     (`/api/visibility`, `launcher_visibility.json`).
- **Release:** v0.12.20/21 live **ohne tui** (run tot); nächstes Tag **v0.12.22** mit tui.
- **Policy:** kein Spielewiese-Deploy.
- **Naechste Aktion:** PR → Merge → Tag `v0.12.22` + GitHub-Assets; Update erst ab 0.12.22
  bringt funktionierendes [run].

## 2026-12-12 - Venice + tui-Default + Visibility-Auge (0.12.22) — IN PROGRESS

### Ship-Welle-Gap (run tot)

Docs-Steward prüft CURRENT_WORK + Push + Release-Asset-Präsenz, **nicht** ob das
Windows-Binary Feature `tui` linkt. `release.yml` kommentierte „volle Features“,
baute aber `cargo build --release` mit `default = ["webview"]` only. Linux baute
explizit `tui,webview`. Folge: Spielewiese/Update-EXE startet Chat-Stub → Exit 2,
Fenster blitzt weg — „run buttons haben keine Funktion“.

### Visibility

Pro Brain neben ↻: Checkbox+👁. An = Status-Probe mit sichtbarem WebView; aus =
headless (bisheriges Verhalten). Persistenz: `%LocalAppData%\webagent\data\launcher_visibility.json`.
