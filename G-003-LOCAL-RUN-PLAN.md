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
| Build-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<ts>-build.log` | `scripts/build-windows.ps1` Output |
| Build-Binary | `target\release\webagent.exe` | mtime, Groesse, SHA256 |
| Diagnose-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<ts>-diagnose-muse-<pid>.log` | No-Send-Diagnose JSON |
| Lauf-Log | `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\<ts>-repl-muse-<pid>.log` | REPL-Session mit Muse |
| Ergebnis-Doc | `docs/G-003-LOCAL-RUN-RESULT.md` | Zusammenfassung des Laufs |
| Mailbox-Eintrag | `to-muse.jsonl` | Heartbeat mit Lauf-Ergebnis |

---

## Entscheidung durch storax/Muse

**Erst wenn alle drei Artefakte (1, 2, 3) vorliegen und validiert sind:**
- storax/Muse entscheiden über den eigentlichen G-003-Lauf
- Kein Live-Send in der Vorbereitungsphase (muse-227 Probe verbraucht)
- Kein Self-Merge, keine Secrets
- Heartbeats nur bei Statuswechsel oder alle 15 Min mit echter Zeit

---

## Status

- [ ] Build auf master 637e50e (scripts/build-windows.ps1)
- [ ] No-Send-Diagnose (ok=true, thread_match=true)
- [ ] Dieser Laufplan (G-003-LOCAL-RUN-PLAN.md) committed
- [ ] storax/Muse Freigabe für eigentlichen Lauf

---

*Erstellt: 2027-01-02T18:45 CET*
*Branch: slice/4-g003-local-run*
*Master: 637e50e (Merge PR #301)*