# G-003 BEWEISNOTIZ — Konsolidierte Evidenz

**Referenz** — Beweis-Dokument für G-003 (Master 36a4f7afd), nicht für Produktion.

## MASTER-SHA
`36a4f7afd` (Merge PR #300, 2026-12-30T19:14:22Z)

## BUILD-KOMMANDO
```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 -Features webview -Profile release
```
**AUSFÜHRUNG:** `C:\Users\lonov\Desktop\spielewiese\webagent-rs`
**ERGEBNIS:** BUILD_OK `exe=target\release\webagent.exe` size=12748800 mtime=2026-12-31T02:04:31+01:00 EXIT=0
**DAUER:** ~12 min (Release, WinLibs GNU, stable-x86_64-pc-windows-gnu)
**TOOLCHAIN:** stable-x86_64-pc-windows-gnu
**RUSTUP_HOME:** `C:\rustup-local`
**WINLIBS_PATH:** `C:\Users\lonov\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64`

---

## NO-SEND-DIAGNOSE (read-only, `--send-probe` NICHT gesetzt)

**Kommando:**
```powershell
.\target\release\webagent.exe diagnose --brain muse --headless --conversation-url https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2 --json
```

**EXIT=0**

**JSON:**
```json
{
  "ok": true,
  "thread_match": true,
  "focused_url_sha256": "59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747",
  "composer_found": true,
  "healthy": true,
  "logged_in": true,
  "send_button_clickable": false,
  "send_button_disabled": false,
  "send_button_visible": false,
  "send_probe": "skipped",
  "session_state": "Ready",
  "assistant_count": 7,
  "brain": "muse",
  "url": "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2",
  "schema_version": 1
}
```

**Logdatei:** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20261231-021550-diagnose-muse-8644.log`

---

## LIVE-SEND-PROBE (muse-227, genau 1 Freigabe, `--send-probe` gesetzt)

**Kommando:**
```powershell
.\target\release\webagent.exe diagnose --brain muse --headless --conversation-url https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2 --send-probe --json
```

**EXIT=0**

**JSON:**
```json
{
  "ok": true,
  "thread_match": true,
  "focused_url_sha256": "59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747",
  "composer_found": true,
  "healthy": true,
  "logged_in": true,
  "send_button_clickable": false,
  "send_button_disabled": false,
  "send_button_visible": false,
  "send_probe": "ok",
  "session_state": "Ready",
  "assistant_count": 7,
  "brain": "muse",
  "url": "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2",
  "schema_version": 1
}
```

**Logdatei:** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20261231-021615-diagnose-muse-6872.log`

**Guard-Log:**
- before-fill/before-send: `focused_url_sha256=59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747` `thread_match=true`
- Relay: pre-submit url=https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2, session_url gepinnt

---

## FOCUSED_URL_SHA256
`59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747` (identisch bei No-Send und Send-Probe)

---

## GIT STATUS --PORCELAIN (webagent-rs)
```
(leer, sauberer Arbeitsbaum)
```

## GIT STATUS --PORCELAIN (webagent-comm)
```
?? __pycache__/
?? to-muse-restored.jsonl
```

---

## STATE.YAML (webagent-comm)
**UNVERÄNDERT**
```yaml
# Koordination (nur Muse schreibt)
G-003: offen
live_review_ok: false
comm_access: nas_share
last_muse_id: muse-20261228-216
last_opencode_id: opencode-20261229-112
```

---

## MUSE-227 STATUS
**VERBRAUCHT** (genau 1 Live-Send-Probe erfolgreich, keine weitere Freigabe erteilt)

---

## KEINE SECRETS IN LOGS/DATEIEN/MAILBOX
## KEIN SELF-MERGE
## TAG/RELEASE/G-003-ABNAHME: STORAX ENTSCHEIDET