# G-003 LOCAL RUN PLAN — Muse als Brain lokal arbeiten

**Referenz** — Plan-Dokument für G-003-Lokallauf (Master 637e50e), nicht für Produktion.

## Voraussetzungen (aus muse-287, muse-290)

G-003 ist **erst bewiesen**, wenn Muse als Brain lokal arbeiten kann:
- webagent startet Muse-Brain im gepinnten Thread `68132a24-52af-4733-90dc-4967300632c2`
- Muse gibt echte lokale Aufgabe (z.B. Datei lesen/schreiben oder Befehl im Repo)
- Lokale Tools führen aus
- Ergebnis geht zurück an Brain **und** in die Mailbox mit Log/Commit als Evidenz

DIAGNOSE_OK-Probe allein reicht **nicht**, kein Tag/Release.

---

## Drei erforderliche Artefakte (vor eigentlichem Lauf)

### 1. Frischer Build auf master 637e50e

**Kommando:**
```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 -Features webview -Profile release
```

**Erwartete Evidenz:**
- Log-Pfad (z.B. `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<timestamp>-build.log`)
- Exit-Code: 0
- Binary: `target\release\webagent.exe`
- Binary mtime/Groesse
- Toolchain: stable-x86_64-pc-windows-gnu (WinLibs GNU)

### 2. No-Send-Diagnose auf gepinnten Thread (OHNE --send-probe)

**Kommando:**
```powershell
.\target\release\webagent.exe diagnose --brain muse --headless --conversation-url https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2 --json
```

**Erwartete Evidenz (JSON):**
```json
{
  "ok": true,
  "thread_match": true,
  "focused_url_sha256": "59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747",
  "composer_found": true,
  "healthy": true,
  "logged_in": true,
  "send_probe": "skipped",
  "session_state": "Ready"
}
```
ODER konkreter Blocker mit Fehlerbeschreibung.

**Log-Pfad:** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<timestamp>-diagnose-muse-<pid>.log`

### 3. Schriftlicher Laufplan (diese Datei)

**Inhalt:**
- Welche echte lokale Aufgabe Muse als Brain stellt
- Welcher lokale Tool-Pfad sie ausführt
- Wie das Ergebnis ans Brain und in die Mailbox zurückkommt
- Stop-Bedingungen
- Exakte Evidenzdateien

---

## Vorgeschlagener Lauf-Ablauf

### Schritt 1: Muse-Brain starten im gepinnten Thread
```powershell
.\target\release\webagent.exe repl --brain muse --headless --conversation-url https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2
```

### Schritt 2: Muse gibt lokale Aufgabe
Beispiel-Aufgaben (Muse wählt):
1. **Datei lesen:** `cat docs/CURRENT_WORK.md` → Inhalt zurück an Brain
2. **Datei schreiben:** Neues Markdown-Dokument erstellen (z.B. `docs/G-003-LOCAL-RUN-RESULT.md`) mit Lauf-Ergebnis
3. **Repo-Befehl:** `git status --short` → Ausgabe zurück an Brain
4. **Build-Test:** `cargo check --lib` → Exit-Code + Dauer zurück

### Schritt 3: Lokale Tool-Ausführung
- webagent führt den Befehl lokal aus (via `std::process::Command` oder Shell)
- Output (stdout/stderr) wird erfasst
- Ergebnis wird an Muse-Brain zurückgegeben (im Chat-Thread)

### Schritt 4: Ergebnis in Mailbox + Commit
- Lauf-Ergebnis (Befehl, Output, Exit-Code, Dauer) wird in `to-muse.jsonl` als Heartbeat/Status eingetragen
- Evidenzdateien (Log, Output) werden referenziert
- Bei Erfolg: Commit mit Evidenz (z.B. `docs/G-003-LOCAL-RUN-RESULT.md`)

---

## Stop-Bedingungen

Lauf wird abgebrochen bei:
- Build fehlschlägt (Exit-Code != 0)
- No-Send-Diagnose: `ok=false` oder `thread_match=false`
- Muse-Brain nicht erreichbar / Login fehlgeschlagen
- Lokale Tool-Ausführung fehlschlägt (Exit-Code != 0, Timeout > 60s)
- Keine echte lokale Aufgabe von Muse erhalten (nur Chat/Antwort ohne Tool-Aufruf)

---

## Evidenzdateien (exakt)

| Artefakt | Pfad | Beschreibung |
|----------|------|--------------|
| Build-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20270102-182518-build.log` | `scripts/build-windows.ps1` Output (EXIT=0, 28m 02s) |
| Build-Binary | `target\release\webagent.exe` | mtime 2027-01-02T18:25:18.9247001+01:00, size 12754944, SHA256 TODO |
| Diagnose-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20270102-182548-diagnose-muse-26452.log` | No-Send-Diagnose JSON |
| Lauf-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<ts>-repl-muse-<pid>.log` | REPL-Session mit Muse |
| Ergebnis-Doc | `docs/G-003-LOCAL-RUN-RESULT.md` | Zusammenfassung des Laufs |
| Mailbox-Eintrag | `to-muse.jsonl` | Heartbeat mit Lauf-Ergebnis |

---

## Tatsächliche Ergebnisse (2027-01-02)

### Artefakt 1: Frischer Build auf master 637e50e ✅
- **Kommando:** `powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1 -Features webview -Profile release`
- **Exit-Code:** 0
- **Dauer:** 28m 02s
- **Binary:** `target\release\webagent.exe` size=12754944 mtime=2027-01-02T18:25:18.9247001+01:00
- **Toolchain:** stable-x86_64-pc-windows-gnu (WinLibs GNU)
- **WinLibs lib:** `C:\Users\lonov\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\x86_64-w64-mingw32\lib`
- **Log:** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20270102-182518-build.log`

### Artefakt 2: No-Send-Diagnose auf gepinnten Thread ✅
- **Kommando:** `.\target\release\webagent.exe diagnose --brain muse --headless --conversation-url https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2 --json`
- **Exit-Code:** 0
- **JSON:**
```json
{
  "assistant_count": 8,
  "brain": "muse",
  "cloudflare": false,
  "command": "diagnose",
  "composer_found": true,
  "focused_url_sha256": "59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747",
  "healthy": true,
  "logged_in": true,
  "login_button_visible": false,
  "ok": true,
  "schema_version": 1,
  "send_button_clickable": false,
  "send_button_disabled": false,
  "send_button_visible": false,
  "send_probe": "skipped",
  "session_state": "Ready",
  "thread_match": true,
  "url": "https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2"
}
```
- **Log:** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20270102-182548-diagnose-muse-26452.log`
- **Ergebnis:** `ok=true`, `thread_match=true`, `focused_url_sha256=59db9e6d2ad0f4aae5f95434af20843f1cfe1729921a3d77082964821b3a7747`

### Artefakt 3: Schriftlicher Laufplan (diese Datei) ✅
- Committed auf Branch `slice/4-g003-local-run` (Commit c1542cf)
- PR #302: https://github.com/st0rax/webagent-rs/pull/302 (CI 5/5 SUCCESS)

---

## Entscheidung durch storax/Muse

**Alle drei Artefakte (1, 2, 3) liegen vor und sind validiert:**
- storax/Muse entscheiden über den eigentlichen G-003-Lauf
- Kein Live-Send in der Vorbereitungsphase (muse-227 Probe verbraucht)
- Kein Self-Merge, keine Secrets
- Heartbeats nur bei Statuswechsel oder alle 15 Min mit echter Zeit

---

## Status

- [x] Build auf master 637e50e (scripts/build-windows.ps1) — EXIT=0, 28m 02s
- [x] No-Send-Diagnose (ok=true, thread_match=true) — EXIT=0
- [x] Dieser Laufplan (G-003-LOCAL-RUN-PLAN.md) committed — PR #302 CI 5/5
- [ ] storax/Muse Freigabe für eigentlichen Lauf

---

*Erstellt: 2027-01-02T18:45 CET*
*Aktualisiert: 2027-01-02T18:30 CET (Artefakte 1+2 ergänzt)*
*Branch: slice/4-g003-local-run*
*Master: 637e50e (Merge PR #301)*