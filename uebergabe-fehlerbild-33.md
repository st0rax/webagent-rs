> **Referenz.** Datierte Uebergabe an Nachfolger-Brains; nach Erledigung archivieren (Dogfood 2026-12-09).

# Uebergabe: Fehlerbild 33 (Kaltstart-Stall) und Dogfood-Befunde

Stand: 2026-12-09, ca. 08:05. Von: Claude (Brain claude, Lauf 20261209-071523-chat-claude-62332). An: Nachfolger (anderes Brain). Der Nutzer ist gerade nicht am Rechner; das Claude-Kontingent ist fast aufgebraucht, deshalb diese Uebergabe.

## 1. Lies in dieser Reihenfolge
1. `quest.md` (Auftrag und Regeln des Dogfoodings)
2. `tagebuch.md`, **Eintrag 12** (Suche nach `## Eintrag 12`, ca. Zeile 456 bis 560). Dort stehen alle Befunde mit Beleg, Ursache und Fix. Lies in Bloecken, das Tool kuerzt lange Ergebnisse.
3. Diese Datei (Stand der Arbeit, offene Schritte)
4. `howtocall.md` (Format der Werkzeugaufrufe) und `wholetthedogsout.md` (Supervisor-Playbook)
5. Logs: `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\`. Wichtigste Dateien: `20261209-071523-chat-claude-62332.jsonl` (Kaltstart-Stall) und die `*-chat-*.jsonl` der letzten Tage (Kaltstart-Statistik).

## 2. Werkzeug-Fallen (alle schon einmal passiert)
* `id` im Werkzeug-Umschlag immer neu zaehlen. In diesem Lauf wurde bis `call_63` vergeben. Mach ab `call_70` weiter, um sicher zu sein.
* `bash` ist PowerShell: `;` statt `&&`, `Set-Location` zuerst. Timeout hoechstens 600 s, laengere Laeufe als `Start-Process` mit Log-Datei und spaeter nachsehen.
* `read`/`write`/`edit` arbeiten nur unter `C:\Users\lonov\Desktop\spielewiese\webagent-rs`. Das bash-cwd ist `spielewiese` (eine Ebene hoeher). Es gibt dort Stub-Dateien `quest.md` und `tagebuch.md`, das echte Tagebuch liegt in `webagent-rs` (Fehlerbild 36).
* Ausgaben sind nicht UTF-8 (Fehlerbild 37), Umlaute erscheinen als Ersatzzeichen. Die Dateien selbst sind gueltiges UTF-8.
* Lange Ergebnisse werden abgeschnitten. In Bloecken lesen (`Select-Object -Skip/-First`).
* Keine Secrets lesen oder schreiben (`WEBAGENT_API_KEY`, Tokens, Cookies).

## 3. Auftrag und Stand
**Auftrag des Nutzers:** Issues im Harness dokumentieren (was, warum, empfohlener Fix), danach per Sub-Prozess testen. Sein Beobachtung: Nach Enter oeffnet sich das WebView-Fenster, ohne Mausbewegung kommt ein Timeout, nach einer Mausbewegung refresht das Fenster und die Bridge tippt. Er startet den Chat immer ueber den Button im Launcher.

**Erledigt:**
* Eintrag 12 im Tagebuch mit Issues 33 bis 41 und Korrekturen.
* **Ursache von 33 eingegrenzt:** `wake_renderer()` (CDP-Mauszeiger-Nudge) wird erst ab dem Senden aufgerufen. Die Startphase (`WebBrainBackend::start()` und `ensure_ready()` in `crates/webagent-transport/src/browser/backend.rs`) weckt den Renderer nicht.
* **Patch auf Branch `fix/ensure-ready-wake-renderer` (nicht committet, nicht gepusht):**
  * `backend.rs`: `self.wake_renderer();` am Anfang jeder Schleifenrunde in `ensure_ready()`; Fortschrittszeile 'Seite bereit nach X s (ensure_ready)', wenn das Warten mindestens 3 s dauerte.
  * `surface.rs`: neuer Test `ensure_ready_wakes_renderer_in_startup_loop` im Modul `wake_renderer_tests`.
* **Rot-Gruen belegt:** Ohne die Fix-Zeile schlaegt der Test fehl ('ensure_ready hat den Renderer nicht angestossen'), mit der Zeile laufen alle 6 Tests des Moduls `wake_renderer_tests`.
* **Kaltstart-Statistik** (12 Chat-Sessions seit 07.12., Zeit zwischen 'Browser-Sitzung wird einmalig gestartet' und 'Sitzung bereit'): min 4 s, Median 37 s, max 88 s, **8 von 12 mindestens 15 s**. Betrifft mehrere Brains (deepseek, qwen, kimi, mistral, chatgpt, zai, claude), also kein Brain-Problem.

**Nicht belegt:**
* Ob der Fix den Stall wirklich beseitigt. Es gab keinen Messlauf mit dem Patch. Es ist weiter offen, ob der Stall in `navigate()` (blockiert, Driver noch nicht gespeichert, dort kann nicht geweckt werden) oder in `ensure_ready()` liegt.
* Der letzte Lauf der gesamten transport-Tests ohne Umgebungsvariablen. Letzter bekannter Stand: 283 bestanden, 1 fehlgeschlagen (`webview_reveal::tests::reveal_then_park_calls_bounds_and_focus`). **Hypothese:** Der Test scheitert nur, weil die Shell `WEBAGENT_KEEP_WINDOWS_VISIBLE=1` gesetzt hat (dann parkt `park_offscreen_unless` nicht). Gegenprobe war gestartet, Ergebnis liegt nicht vor. Wiederholen: Umgebungsvariablen `WEBAGENT_*` leeren, dann `cargo test -p webagent-transport --lib`. Ist der Test auch ohne Variable rot, vergleiche mit `git stash` auf `master`.

## 4. So baust und testest du (wichtig)
Der MSVC-Linker (`link.exe`) fehlt auf diesem Rechner, der Standard-Build (`cargo test`) scheitert deshalb schon bei `proc-macro2`. **Es funktioniert mit der GNU-Toolchain**, die installiert ist:

```powershell
Set-Location 'C:/Users/lonov/Desktop/spielewiese/webagent-rs'
$env:CARGO_TARGET_DIR = 'C:/Users/lonov/AppData/Local/Temp/wa-target-gnu'
cargo +stable-x86_64-pc-windows-gnu test -p webagent-transport --lib wake_renderer_tests
```
Erstbuild ca. 1,5 Minuten, die ganze transport-lib ca. 45 s Laufzeit. Lange Laeufe als `Start-Process ... -RedirectStandardOutput/-RedirectStandardError` starten und die Logdateien lesen (Temp-Pfad `C:/Users/lonov/AppData/Local/Temp/`). Das Target-Verzeichnis liegt bewusst ausserhalb des Repos.

## 5. Naechste Schritte (in dieser Reihenfolge)
1. Gegenprobe zum Fehlschlag oben (ohne `WEBAGENT_*` in der Umgebung).
2. `git diff` pruefen, dann lokal committen. Konventionen: `CONTRIBUTING.md`, Identitaet ueber `scripts/commit-as-agent.ps1`, Branch-Schema `fix/...`. **Kein Push ohne Freigabe des Nutzers.** Der Taskboard-Eintrag (`docs/TASKBOARD.json`) wurde noch nicht angelegt, das gehoert laut `START_HERE.md` zur Aufgabenuebernahme.
3. **Messung mit dem Patch** (Side Quest M): Temp-Build der EXE mit der GNU-Toolchain (`cargo +stable-x86_64-pc-windows-gnu build ...` ins Temp-Target), diese Temp-EXE starten, **nicht die Produktiv-EXE (`spielewiese\webagent.exe`) ersetzen**. Mehrere Kaltstarts, Maus nicht bewegen, Luecke aus der jsonl auslesen (Auswertung wie oben). Der Nutzer startet normalerweise per Launcher-Button, dessen Umgebung (Sichtbar-Flag, Timeouts) steht in `crates/webagent-webui/src/launcher.rs`, Funktion `spawn_chat`. Bei Messungen aus einem Sub-Prozess dieselben Umgebungsvariablen setzen: `WEBAGENT_KEEP_WINDOWS_VISIBLE=1`, `WEBAGENT_USE_SHARED_BROWSER=0`, `WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS=45000`, `WEBAGENT_BROWSER_NAV_TIMEOUT_MS=60000`. Vorsicht: Ein zweiter Chat mit demselben Brain und Profil kann den laufenden stoeren, nimm ein anderes Brain oder warte, bis kein Chat laeuft. Der Chat-Start stoppt die api-serve-Bridge.
4. Ergebnis als **Eintrag 13** ins Tagebuch (unten anhaengen, vor 'Wie du dieses Tagebuch pflegst'): Messwerte, welche Signatur verschwunden ist, was offen bleibt.
5. Falls der Stall bleibt: Phasenzeilen vor und nach `navigate()` einbauen, waehrend des Stalls per CDP `document.visibilityState` und `document.hasFocus()` auslesen und `Page.captureScreenshot` testen.
6. Danach die uebrigen Punkte aus Eintrag 12 nach Prioritaet: 34 (Tool-Beschreibungen leer), 35 (Scraper uebernimmt UI-Text, `selectors/claude.json` liegt doppelt), 36 bis 41.

## 6. Regeln
* Kein Deploy, keine Produktiv-EXE tauschen, kein Push, kein Merge ohne Freigabe.
* Nicht spam-retrien bei `renderer_unresponsive` oder `circuit_open`, Signatur dokumentieren.
* Befunde und Stolperer sofort als Eintrag im Tagebuch festhalten (Signatur, Beleg, Fix, welche Signatur danach verschwinden soll).
* Der Nutzer will keine Befehle auswendig lernen: Alles, was er tun muss, soll ein Klick im Launcher sein. Sag ihm in der Rueckmeldung knapp, was er tun soll, ohne CLI-Kommandos.
