## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch/PR:** `fix/venice-login-edge-spam` → [#223](https://github.com/st0rax/webagent-rs/pull/223) (0.12.22: Edge-spam + tui-Default + Visibility-Auge)
- **Goal-Audit 1–7:** **ERFÜLLT** (Belege unten) — Stand Code/`master`-Releases **v0.12.20/21** + lokale Registry + Unit-Tests 2026-12-12
- **Offen (nicht Goal-Scope):** Windows-EXE ohne `tui` → [run] tot bis **v0.12.22**; Spielewiese noch 0.12.20; kein Deploy-Auftrag
- **Naechste Aktion:** CI #223 → Merge → Tag `v0.12.22`

## Goal-Audit (1–7) — 2026-12-12

| # | Anforderung | Beleg |
|---|-------------|--------|
| 1 | E-Mail je Brain/Slot, account-N↔Mail | `account_slots` align/fill/plausible; **15/15** Tests; lokale Registry claude/chatgpt/… acct-1…6 = email_order[0..5] **OK**; kimi acct-6 logged_out/leer ok |
| 2 | Update .sha256-Size + Hash | `launcher_github` MIN_DOWNLOAD_SHA/EXE + MZ (#220); **7/7** Tests inkl. Live-Download `.sha256`; EXE 0.12.20 enthält `verdächtig klein` + Asset-Name |
| 3 | Refresh ↻ pro Brain | `launcher.html` `brain-refresh` → `loadStatus(b.id)`; HTML-Assert; String in 0.12.20-EXE |
| 4 | Status TTL/Skip | `STATUS_TTL_MS` 3d + confirm/cached; Assert; String in EXE |
| 5 | Pool-Checkbox kein Vollscan | `postAction(..., false)` + `loadCachedStatus`; Assert; String in EXE |
| 6 | Claude-Anzeige ohne Löcher | `displaySlotId` = acct-N→account-N (nie Mail-Index); Registry 1…6 sequentiell; String in EXE |
| 7 | venice.ai Brain | `BRAIN_TABLE` + `venice.json`; Release ab 0.12.19 (#218); lokale `venice.json` acct-2 logged_in; `venice.ai` in EXE |

## 2026-12-12 - Venice + tui-Default + Visibility-Auge (0.12.22) — PR #223

Ship-Welle-Gap: Docs-Steward prüfte nicht Feature `tui` → Windows-Release nur `webview`. Fix: `default=[webview,tui]` + Assert-Skript. Auge neben ↻ → `/api/visibility`.
