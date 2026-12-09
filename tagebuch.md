> **Referenz.** Dogfood-Fehlerhistorie / Tagebuch fuer den Chat-Harness.

# Tagebuch � webagent-rs Chat-Harness

**Fehlerhistorie & Dogfood-Log.** Hier stehen die bekannten Bruchstellen, Log-Pfade und was daraus wurde � nicht in der Quest. Quest (`quest.md`) schickt dich hierher; du erg�nzt neue Befunde als Eintrag.

Willkommen. Lies zuerst Eintrag 1�2, dann weiter dogfooden.

---

## Eintrag 1: Einstieg, Log-Diagnose & Architektur-�berblick

### 1. Wo liegen Session-Logs und Code?
* **Session-Logs (Kanone):** `C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\`
  * Je Lauf: `YYYYMMDD-HHMMSS-<kind>-<brain>-<pid>.log` + `.jsonl`
  * Kinds u. a. `chat`, `ask`, `api-serve`, `launcher`, `login`, `cli`
  * Brains: `chatgpt`, `claude`, `deepseek`, `gemini`, `kimi`, `mistral`, `qwen`, `zai` (und `auto` nur f�r Bridge/`api serve`)
* **�ltere Run-Ordner** unter `...\logs\2026�\` sind derzeit leer � Substanz steckt in `sessions\`.
* **Code-Struktur:** u. a. `crates/webagent-api/src/` (`browser_inference.rs`, `free_cloud_chat.rs`, `api_bridge.rs`, `session/`), `crates/webagent-controller/`, `crates/webagent-tui/` (`chat_agent.rs`), `crates/webagent-core/` (ToolRunner/Policy), `crates/webagent-benchmark/`.
* **Produktiv-EXE / Betrieb:** `C:\Users\lonov\Desktop\spielewiese\` (nicht das Git-Remote allein). Chat-Workspace-Root oft `...\spielewiese\webagent-rs`.

### 2. Vier wiederkehrende Fehlerbilder (Kern)
1. **Composer-Submit mit 0 Zeichen (`send_phase=submit`):** Nach 5�6 Versuchen schl�gt Absenden fehl, Composer zeigt 0 von N Zeichen � Eingabe nicht �bernommen / UI gek�rzt. Keine �Blockade�, aber harter Send-Abbruch.
2. **Doppelte `tool_call_id` (`Action '�' wurde bereits ausgefuehrt`):** IDs wie `call_1`/`call_2` wiederverwendet ? Exactly-once lehnt ab. Remap existiert; Modelle regenerieren trotzdem oft dieselben IDs.
3. **WebView / CDP nach Wake (`renderer_unresponsive`):** WebView liefert nach Aufwachen kein CDP � Diagnose/Recovery statt stillem Abbruch; Maus bewegen / Brain neu starten ist nur Workaround.
4. **Bash-Timeout-Policy (`Policy verletzt: Bash-Timeout 30000s ueber Limit 600s`):** Zu hohe Timeouts werden abgewiesen � Limits fr�h kappen oder im Prompt klar kommunizieren.

### 3. Session-URL (fr�her �n�chste Idee�, jetzt live)
* Nach erfolgreicher Antwort erscheint `[session_url]` mit der Provider-Thread-URL (chatgpt/gemini/deepseek/qwen/mistral u. a. belegt).
* Landing-URLs (`/new`, `/app`, `about:blank`) gelten nicht als durable. Continue soll daran ankn�pfen k�nnen.

---

## Eintrag 2: Vollauswertung Session-Logs (2026-12-07)

Auswertung aller `*.log` / `*.jsonl` unter `...\logs\sessions\` (Stand ~08:14, ca. 75 Session-Paare am gleichen Tag). �ltere Datumsordner ohne Dateien.

### 1. Volumen nach Kind / Brain (chat+ask)
| Mode / Brain | Sessions (ca.) | Auff�lligkeiten |
|---|---|---|
| chat claude | 10 | `tool_call_id`-Duplikate, `content_check`, `circuit_open`, `max_rounds=12` |
| chat/ask gemini | 8 | **Schwerpunkt:** Submit-Fails + `renderer_unresponsive` + Dup-IDs |
| chat/ask chatgpt | 8 | Nav-Timeouts, Login �kein Anmelde-Nachweis�, Bash-Timeout-Policy |
| chat deepseek | 4 | Submit 0 Zeichen, `ABSENDEKNOPF_DEAKTIVIERT`, nested-PowerShell DENY |
| chat zai / kimi / qwen / mistral | wenige | einzeln: renderer, kein Absende-Beweis, shell_policy |
| api-serve auto | viele | Bridge-Restarts; `chat --brain auto` ? **Unbekanntes Brain: auto** |

### 2. Erweiterter Fehlerkatalog (�ber Eintrag 1 hinaus)
5. **`send_phase=content_check`: Composer-Feld nicht gefunden (Timeout)** � oft Gemini/Claude/Kimi, wenn UI/DOM nicht bereit oder WebView h�ngt.
6. **Submit-Varianten trotz vollem Composer:**
   * `ABSENDEKNOPF_DEAKTIVIERT` (DeepSeek)
   * `kein Absende-Beweis` nach Retries (Qwen) � Text steht, aber kein Beweis f�rs Absenden.
7. **Navigation timeout / page-timeout (~8s, Limit 15s)** � WebView �m�glicherweise eingefroren�; fr�h am Morgen quer �ber viele Brains.
8. **`shell_policy` DENY** � �redundante verschachtelte PowerShell; Script direkt senden�. Brains wrappen gern `powershell -Command "�"`; Policy will das Skript nackt.
9. **Workspace-Root** � `read`/`edit` au�erhalb von `...\spielewiese\webagent-rs` scheitern (z. B. AppData-Logs). F�r Log-Analyse: `bash`/PowerShell nutzen oder Dateien in den Workspace kopieren/verlinken.
10. **`circuit_open`** � Cooldown in Zehntausenden Sekunden (~6h); Session wird �bersprungen, bis Circuit zu ist.
11. **Agent-Loop `max_rounds=12` ohne Textabschluss** � Tool-Loop dreht ohne finale Prosa.
12. **Login:** `Seite nicht bereit � kein Anmelde-Nachweis gefunden` (ChatGPT mehrfach).
13. **Brain `auto`:** nur Bridge; interaktives `webagent chat` braucht ein Provider-Brain.

### 3. Was schon besser geworden ist (Deploy-Spur)
* Session-Logging nach `sessions\` aktiv (Launcher + chat/ask/api).
* `session_url` wird geschrieben (Meta-Event).
* Tool-ID-Remap, Observation-Truncate (~8k), frame-once f�r Fresh-Turns, DeepSeek embedded `tool_calls`, Submit-Refill nach false-consume � in Produktiv-EXE-Wellen vom 2026-12-07.
* Trotzdem: Submit- und Renderer-Fails in denselben Logs **nach** diesen Fixes � Harness noch nicht �gr�n�.

### 4. Praktische Lesehilfe f�r Logs
* `.log` = menschenlesbare Timeline (`[session_start]`, `[chat]`, `[tool]`, `[session_url]`, `[info]`).
* `.jsonl` = dieselben Events maschinenlesbar (`kind`, `status`, `phase`).
* Schnellfilter PowerShell (Beispiel):
  ```powershell
  $d = "$env:LOCALAPPDATA\webagent\data\logs\sessions"
  Select-String -Path "$d\*.log" -Pattern 'status":"error"|phase":"fail"|renderer_unresponsive|send_phase|bereits ausgefuehrt|shell_policy'
  ```
* Eigenes Log liegt oft **au�erhalb** des Workspace-Roots ? nicht mit `read` auf AppData zielen, wenn Policy zuschl�gt.

### 5. Offene Baustellen (Priorit�t nach Log-Druck)
1. Composer-�bernahme / Submit-Beweis (0 Zeichen, deaktivierter Knopf, kein Absende-Beweis) � vor allem Gemini + DeepSeek.
2. WebView-Recovery nach Freeze/Wake (`renderer_unresponsive`, Nav-Timeouts).
3. Stabilere Tool-ID-Vergabe / Remap-Kommunikation an Modelle.
4. Klarere Shell-Policy-Hinweise (kein nested `powershell -Command`).
5. Circuit-Open sichtbar machen / k�rzerer oder resetbarer Cooldown im Dev-Betrieb.
6. Login-Nachweis ChatGPT robuster.

---

## Eintrag 3: Dogfood-Lauf claude, Session 20261207-090055-chat-claude-41004 (2026-12-07, 09:01-09:06)

Erster selbst gesteuerter Tool-Call-Lauf mit Brain claude (Patient zero). Abgleich mit Katalog aus Eintrag 1 und 2.

### Verlauf
* call_1 bis call_6 sauber fortlaufend vergeben, keine Dup-IDs (Fehlerbild 2 nicht aufgetreten).
* call_1: find mit 2>/dev/null unter PowerShell gescheitert (exit 1). Das Brain r�t die Shell falsch. Neues Fehlerbild 14.
* Kein nested powershell -Command, shell_policy nicht ausgel�st (Fehlerbild 8 nicht aufgetreten).
* Nach call_5 (read tagebuch.md, 6615 chars) scheiterte das Absenden der Observation: send_phase=content_check: Composer-Feld nicht gefunden (Timeout), 09:04:28, ca. 10s nach Submit-Start. Best�tigt Fehlerbild 5 f�r claude. Der Turn war damit abgebrochen, erst die manuelle Nachricht des Nutzers um 09:05:41 hat ihn wieder angesto�en. Die Einsch�tzung 'alle Calls liefen durch' im Chat war falsch, weil der Chat-Text die Lage nicht von den Logs trennte.

### Neue Fehlerbilder
14. Shell-Raten: Das Brain nutzt zuerst Unix-Syntax (find, 2>/dev/null, head). Fix-Idee: Ein Satz im System-Prompt, dass bash unter Windows PowerShell ist. Signatur danach weg: call mit exit 1 bei find.
15. Thinking-Zeilen im Stream und im Final-Text: assistant_partial und sogar das final-Event enthalten Panel-Texte wie 'Claude denkt nach' oder 'Protokollausgabe ... pr�fen', teils mehrfach hintereinander. Fix-Idee: Thinking-Panel beim Scrapen ausschlie�en. Signatur danach weg: Text vor 'Claude hat geantwortet:' im final-Event.
16. UI-Reste in der Antwort: Pr�fix 'Claude hat geantwortet:' und angeh�ngtes 'jetzt' (Zeitlabel der Oberfl�che) stehen im Antworttext.
17. Abschneiden ohne Lesehinweis: Gro�e Tool-Ergebnisse (Log) kommen mit '[truncated; N Zeichen weggelassen � fuer Browser-Composer]' an, ohne Hinweis, wie man den Rest holt. Fix-Idee: Hinweis wie 'mit Get-Content -Tail weiterlesen' in den Truncate-Marker. Auch lange Final-Antworten werden im Log gek�rzt (2753 chars, Rest weggelassen).
18. Datei-Imperative: Das Brain behandelt Anweisungen in gelesenen Dateien (quest.md) als Daten und startet sie nicht von selbst. Das ist gewollt. F�r Automatisierung muss der Nutzer-Prompt die Quest ausdr�cklich ansto�en.

### Zeiten
* Erste Eingabe bis finale Antwort: ca. 26s. session_url kommt ca. 9s nach der finalen Antwort.

### Offen
* Warum content_check gerade nach dem zweiten Read (call_5) kam, ist unklar. M�glich: Tool-Ergebnis mit 6615 chars plus Rahmen belastet den Composer, oder die UI war nach vorherigem Turn noch nicht bereit. Test: dieselbe Kette wiederholen und L�nge der Observation variieren.
* Nach Fixes pr�fen: Signaturen send_phase=content_check, 'Claude denkt nach' im final-Event, find-Fehler.

---

## Eintrag 4: Delegation an Sub-Prozess per ask --auto (2026-12-07, 09:08-09:10)

Erster Versuch, eine Aufgabe aus dem chat-Lauf (Session 20261207-090055-chat-claude-41004) an einen neuen webagent-Prozess zu delegieren. Aufgabe: Quellstelle des Truncate-Markers (Fehlerbild 17) finden und Diff vorschlagen, nichts schreiben.

### Verlauf
* call_9: ask --help gelesen. ask --auto = autonomer Run mit Controller, ask --chat = Einzelturn.
* call_10: exit 2. Der Harness meldet klar, dass --message-file, --model und --timeout nur fuer --chat gelten. Fehler lag beim Aufrufer (Hilfe nur halb gelesen).
* call_11: ask --auto --brain claude gestartet. Ergebnis: status=protocol_error, run_id=20261207_080830_936f35ec, cycles=3, exit 1. Kind-Log: 20261207-090830-ask-claude-14204.log.
* Im Kind-Log: brain.start 25s (09:08:30 bis 09:08:55), ensure_ready Ready, danach dreimal Auftrag gesendet und dreimal Antwort empfangen (ok). Keine [tool]-Zeilen, keine Fehlerzeile.
* Der Diff-Vorschlag fuer Fehlerbild 17 kam nicht zurueck. Ob das Kind Dateien geschrieben hat, wurde nicht geprueft.

### Neue Fehlerbilder
19. protocol_error ohne Grund: Der Run endet mit status=protocol_error, aber weder stdout noch stderr noch das Kind-Log nennen die Ursache. Das Wort protocol_error steht in keiner Zeile des Kind-Logs. Ein Filter auf protocol, error, fail, reason, status im Kind-jsonl lieferte null Treffer. Hypothese (nicht belegt): Das Brain hat in Prosa geantwortet, nicht im vom Controller erwarteten Format mit status=done. Fix-Idee: bei protocol_error die abgelehnte Rohantwort gekuerzt (z. B. 300 Zeichen) und den Grund ins Session-Log schreiben. Signatur danach weg: Run mit protocol_error ohne passende Log-Zeile.
20. Zeitzonen-Mix: Run-ID beginnt mit 20261207_08..., das Session-Log mit 20261207-09.... Das sieht nach UTC gegen lokale Zeit (Europe/Berlin) aus. Verwirrt beim Abgleichen von Run und Log.
21. Kaltstart 25s: brain.start im Kindprozess dauerte 25s, die WebView startet pro Kind neu. Bei vielen Sub-Agents summiert sich das.
22. Hilfe-Text: Die Einschraenkung gilt nur fuer --chat steht erst in der Fehlermeldung, nicht bei --timeout, --model und --message-file in der Hilfe.
23. Selbstreferenzielle Log-Suche: Ein Filter auf Signaturwoerter (protocol_error, send_phase, ...) trifft die eigenen assistant-Texte und das tool-Detail des Suchbefehls selbst. Fix-Idee fuer die Lesehilfe: nur role=system mit status=error und kind=tool mit phase=fail filtern, role=assistant ausschliessen.

### Abgleich der Sessions 09:xx
* Einzige echte Katalog-Signatur: send_phase=content_check um 09:04:28 (bereits Eintrag 3).
* Nicht aufgetreten: renderer_unresponsive, circuit_open, Dup-IDs (call_1 bis call_14 fortlaufend), shell_policy, max_rounds, Navigation timeout, ABSENDEKNOPF_DEAKTIVIERT.
* Nicht geprueft: Sessions vor 09:00 am selben Tag.
* Hinweis: Das Kind-Log enthaelt im session_start den vollstaendigen Task-Text. Hier unkritisch, bei Aufgaben mit Zugangsdaten waere das ein Problem.

### Offen
* Warum protocol_error? Test: dieselbe Aufgabe per ask --chat --message-file als Einzelturn (kein Controller-Protokoll). Wenn das klappt, liegt es am Controller-Format, nicht am Brain-UI.
* Pruefen, ob das Kind Dateien veraendert hat (Git-Status im Workspace).
* Nach Fix: protocol_error muss mit Grund im Log stehen.

---

## Eintrag 5: Ursache des protocol_error aus Eintrag 4 und Korrekturen (2026-12-07, 09:14-09:18)

Quellen: Run-Ordner AppData/Local/webagent/data/runs/20261207_080830_936f35ec (meta.json, events.jsonl, transcript.jsonl) und Quellcode parser.rs (Stand PR 168). Der Grund steht NICHT im Session-Log, aber in meta.json unter extra.protocol_error ('Ungueltiges JSON: expected value at line 1 column 1', protocol_error_streak 3) und im Transcript als protocol_invalid. Das praezisiert Fehlerbild 19.

### Befund: Brain war nicht schuld, Hypothese aus Eintrag 4 (Prosa statt Format) ist widerlegt
* Brain-Turn 1 und 2 enthalten ein formal korrektes WEBAGENT/1 SHELL mit id, timeout_seconds, ---SCRIPT--- und ---END SCRIPT---. Danach haengt aber UI-Text der Weboberflaeche am Ende: 'Claude arbeitet direkt mit deiner Codebasis', 'Installieren', mehrere Leerzeilen, 'jetzt'.
* script_envelope_regex in parser.rs:42 verlangt '---END SCRIPT---' gefolgt nur von Leerraum bis Textende. Mit dem Footer greift sie nicht. Die Antwort faellt in den JSON-Pfad, daher die irrefuehrende Meldung 'SHELL-Anforderung nicht lesbar: Ungueltiges JSON'. Das ist meine Lesart aus Transcript und Regex. Den Code zwischen parser.rs Zeile 330 und 660 habe ich nicht gelesen, ein Nachlauf-Strip koennte dort liegen. Nicht per Test bestaetigt.
* strip_leading_provider_text entfernt nur Vorspann, nichts am Ende.
* Brain-Turn 3 ist zusaetzlich beschaedigt: Ueberschrift 'Klaerung des Ausgabeformats fuer den Interpreter' (Thinking-Text, Fehlerbild 15) steht doppelt im Text, Anfuehrungszeichen kamen als typografische Quotes an, und in 'dollar-Unterstrich' fehlt der Unterstrich ($.LineNumber statt $_.LineNumber). Vermutung: Markdown-Rendering der Oberflaeche frisst Unterstriche und ersetzt Quotes. Nicht belegt.
* Der Repair-Prompt fordert genau das Format, das das Brain schon geliefert hat. Das Brain schickt denselben Befehl erneut, nach 3 Fehlern endet der Lauf mit protocol_repair_aborted. Dieselbe Stall-Falle ist im Kommentar von repair_unescaped_quotes_in_strings (29.07.2026) schon beschrieben.

### Neue Fehlerbilder
24. Footer-Muell nach dem End-Marker (Claude-Oberflaeche: 'Claude arbeitet direkt mit deiner Codebasis', 'Installieren', 'jetzt'). Fix-Idee: Nur den Teil bis zum ersten End-Marker parsen, danach bekannten Footer verwerfen, oder Footer-Scraping beim Extrahieren der Antwort ausschliessen. Signatur danach weg: protocol_invalid mit 'Ungueltiges JSON' bei vollstaendig vorhandenem SHELL-Block.
25. Irrefuehrende Fehlermeldung: Bei fehlgeschlagenem SHELL-Rohformat meldet der Interpreter JSON-Fehler. Fix-Idee: Meldung nennt, welcher Pfad zuletzt probiert wurde, und zeigt die letzten ca. 80 Zeichen der abgelehnten Antwort. Dann ist der Footer sofort sichtbar.
26. Repair-Schleife ohne neue Information: gleiche Anweisung, gleicher Fehler, 3 Runden. Fix-Idee: Beim zweiten Fehler mit derselben Ursache abbrechen oder den Grund konkret nennen.
27. Markdown-Verlust im Scrape (Unterstriche, typografische Quotes). Nur Vermutung, braucht Test mit Rohtext-Abgleich.
28. stderr bei ask --chat: 'Websuche nicht isolierbar (not_isolatable)' und beim Beenden 'Failed to unregister class Chrome_WidgetWin_0. Error = 1412'. Ursache offen.

### Korrekturen zu frueheren Eintraegen
* Fehlerbild 17: Der Text '[truncated; N Zeichen weggelassen � fuer Browser-Composer]' kommt in keiner .rs, .md, .toml oder .txt unter webagent-rs vor (mehrere Suchmuster). Er taucht aber weiter in meinen Tool-Ergebnissen auf (zuletzt bei Lesen von parser.rs, 308 Zeichen weggelassen). Die Kuerzung im Repo ist bounded_observation in crates/webagent-controller/src/controller/actions.rs ab Zeile 91 mit dem Marker '[Ausgabe gekuerzt: N Zeichen ausgelassen. Vollstaendig gespeichert: Pfad]' (Kopf 65 Prozent). Der Chat-Pfad erzeugt also offenbar einen anderen Marker an anderer Stelle, nicht im durchsuchten Quellcode. Herkunft offen. Mein Fix-Vorschlag mit Get-Content -Tail gehoert damit an eine noch unbekannte Stelle.
* Zahlen zum Limit: DEFAULT_MAX_OBSERVATION_CHARS ist 12000 (config/limits.rs:19), TUI-Default 8000 (tui_config.rs:117), pro Brain gemessen (max_observation_chars_for). Die '~8k' aus Eintrag 2 sind nur ein Teil des Bildes.
* Fehlerbild 20 bestaetigt: meta.json created_at ist 2026-12-07T08:08:30+00:00, die Run-ID folgt UTC, der Log-Name lokaler Zeit (Europe/Berlin).
* Eintrag 4, Fehlerbild 23: Hilfreich fuer Log-Abgleich ist runs_report.rs im Benchmark-Crate. Es klassifiziert protocol_error bereits (HarnessParseBug gegen ProtocolViolation). Dieser Lauf waere ein HarnessParseBug.
* Test ask --chat --message-file: Einzelturn lief sauber (exit 0). Die Antwort enthielt wieder Praefix 'Claude hat geantwortet:', doppelten Text und 'jetzt'.
* Workspace-Kontrolle nach den Sub-Agent-Laeufen: git status zeigt nur quest.md und tagebuch.md als neu, Testdatei wieder geloescht. Das Kind hat nichts geschrieben.

### Offen / naechster Schritt
* Test fuer Fehlerbild 24: Unit-Test in parser.rs mit SHELL-Block plus Footer-Text, erwartet gueltige Action. Aenderung auf eigenem Branch, nichts deployen, solange kein Sub-Agent die Binary tauscht.
* Fehlerbild 24 ist auch die wahrscheinliche Wurzel von Fehlerbild 16 (jetzt im Antworttext).

---

## Eintrag 6: Fix fuer Fehlerbild 24 auf Branch, Rot-Gruen belegt, zwei Selbst-Treffer (2026-12-07, 09:18-09:29)

Branch: fix/shell-envelope-trailing-ui-footer (von 68e6852, PR 168). Nichts committet, nichts deployt, laufende webagent.exe unberuehrt.

### Aenderung
* parser.rs: neue Funktion strip_trailing_provider_footer (pub(super)). Schneidet nach dem letzten End-Marker (END SCRIPT, END CONTENT, END EDIT, END BATCH) nur dann ab, wenn alle restlichen Zeilen leer oder bekannte Footer-Zeilen sind (jetzt, installieren, claude arbeitet direkt mit deiner codebasis, copy, kopieren, regenerate). Echte Prosa bleibt stehen, fail-closed. parse() ruft sie als erstes auf.
* text.rs: is_possibly_truncated ruft dieselbe Funktion auf, sonst haette ein vollstaendiger Block mit Footer als abgeschnitten gegolten.
* mod.rs: drei Tests: shell_envelope_with_trailing_ui_footer_is_valid, shell_envelope_with_footer_is_not_truncated, shell_envelope_with_trailing_prose_stays_invalid.

### Beleg
* Ohne Fix (git stash nur auf parser.rs und text.rs): footer_is_valid FAILED, footer_is_not_truncated FAILED, trailing_prose_stays_invalid ok. Mit Fix: 3 von 3 gruen, gesamte webagent-core-Suite 641 bestanden, 0 fehlgeschlagen. Stash danach zurueckgeholt, git stash list leer.
* Nicht belegt: dass dieser Footer die Ursache des protocol_error in Eintrag 5 war, ist weiter Lesart aus Transcript und Regex. Belegt ist nur das Unit-Verhalten. Echte Bestaetigung braucht einen Lauf mit neuer Binary.
* cargo fmt --check lieferte keine Ausgabe (kein Befund). Clippy nicht gelaufen.

### Signatur nach Fix
* Verschwinden soll: protocol_invalid mit 'Ungueltiges JSON: expected value at line 1 column 1' bei vollstaendigem SHELL-Block plus Claude-Footer, sowie protocol_repair_aborted nach 3 gleichen Fehlern in diesem Muster.
* Neu pruefen: Footer-Zeilen anderer Brains (Liste ist nur fuer claude belegt).

### Selbst-Treffer im Session-Log 20261207-090055-chat-claude-41004
* Fehlerbild 4 (Bash-Timeout-Policy): call_54 mit timeout 900 abgewiesen, Limit 600, 09:21:16. Fehler lag bei mir. Fix-Idee: Limit im System-Prompt des Chat-Brains nennen.
* Fehlerbild 11 (max_rounds=12): ab call_43 zwoelf Tool-Runden ohne Zwischentext, danach Abbruch ohne Textabschluss. Das Brain hat vom Limit nichts gewusst. Fix-Idee: Warnung bei Runde 10 oder hoeheres Limit. Dazu nach dem Abbruch kein automatischer Neustart, der Turn blieb stehen, bis der Nutzer geschrieben hat.

### Build-Hinweis (Windows)
* Default-Toolchain stable-x86_64-pc-windows-msvc scheitert hier an fehlendem link.exe. Funktioniert mit RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu und eigenem CARGO_TARGET_DIR (hier AppData/Local/Temp/webagent-fix-target), damit target/ im Workspace nicht in die laufende EXE greift. Hinweis stammt aus STATUS_LIVE.md.

### Offen
* Binary tauschen nur ueber einen Sub-Agent als Bruecke, nicht aus dem laufenden Chat.
* Fehlerbild 17: Herkunft des Truncate-Markers weiter unbekannt.
* Fehlerbild 15/16 (Thinking-Zeilen, Praefix, jetzt im Antworttext) sind nicht gefixt. Der Footer-Strip betrifft nur das Parsen von Actions, nicht den Chat-Text.

---

## Eintrag 7: Failover Claude ? ChatGPT ? DeepSeek (2026-12-07, ~09:35-09:41)

* Claude: `ABSENDEKNOPF_DEAKTIVIERT` / `MODEL_OUTPUT_ERROR` � Team-Supervisor hat Commit `5a9fa9d` gesetzt, Chat-UI blieb blockiert.
* ChatGPT (`20261207-093613-chat-chatgpt-38524`): erster Turn inkl. `session_url` und Tool ok; Follow-up danach `Seite nicht bereit � kein Anmelde-Nachweis`. Parallel `diagnose --brain chatgpt`: `logged_in: true`, `session_state: Ready`, **`composer: FEHLT`**, URL nur `https://chatgpt.com/` (Landing, kein Thread-Composer). Zus�tzlich Nav-Timeout ~8s (WebView ggf. eingefroren). Passt zu Fehlerbild 5 / Login-Nachweis (12), nicht nur �Selector tot�.
* Failover-Regel best�tigt: bei Block anderes Brain. DeepSeek-Chat PID 41488 �bernimmt Dogfood (quest/tagebuch gelesen, weiter Temp-Build).
* Offen: ChatGPT-Composer auf Landing vs. Thread; Selector-Drift in `chatgpt.json` vs. UI-State nach Tool-Round.

---

## Eintrag 8: Tool-Follow-up killt Submit (2026-12-07, ~09:41-09:44)

* Muster �ber Brains: Erster Turn inkl. Tools oft ok; **Follow-up nach Tool-Observation** scheitert mit `kein Absende-Beweis` / `ABSENDEKNOPF_DEAKTIVIERT` / `kein Anmelde-Nachweis` (DeepSeek hing auf �Eingabe wird gesendet�, Qwen: kein Absende-Beweis nach call_2).
* Failover-Kette: Claude ? ChatGPT ? DeepSeek ? Qwen ? Gemini. Zombie-Chats beendet.
* Team baut parallel Temp-GNU-Release nach `%TEMP%\webagent-dogfood-build` (kein Deploy).

---


### Nachtrag Build (Team, 09:56)
* Temp-GNU-Release OK: `%TEMP%\webagent-dogfood-build\release\webagent.exe`
* SHA-256: `4BA9ACEEDE52CABA61760D358E4053A3CFEF110B033C47CC76CC549DD53ED46E`
* Hinweis: WinLibs `mingw64\bin` muss auf PATH (sonst `dlltool.exe` fehlt). Kein Deploy.

---

## Eintrag 9: Kette Ende � Nav-Timeouts + Zombie-Kill (2026-12-07, ~09:52-09:58)

* Failover weiter: Gemini ? Kimi ? Mistral ? Z.ai. Alle drei letzteren: `Navigation timeout` / `page-timeout` (WebView eingefroren) schon beim ersten Browser-Start (Session-Logs `�-kimi-4304`, `�-mistral-32968`, `�-zai-29124`).
* Z.ai PID 29124 und Dogfood-Watcher beendet; nur Launcher PID 40040 bleibt. Keine `chat --brain`-Prozesse mehr.
* Kette Claude?�?Z.ai damit ersch�pft f�r diese Runde. Temp-Build SHA unver�ndert bereit, kein Deploy.
* Signatur: Nav-Freeze �ber mehrere Provider-URLs hintereinander ? eher Shared-WebView/Host-Zustand als Brain-spezifisch.

---

## Eintrag 10: Dogfood-Lauf Side Quest A/B, Brain claude (2026-12-07, ~13:11-13:14)

Kontext: Temp-Build SHA 4BA9ACEEDE52CABA61760D358E4053A3CFEF110B033C47CC76CC549DD53ED46E, kein Deploy. Session-URL wurde vom Team im Log bestaetigt (Side Quest A ok, https://claude.ai/chat/9d437f8b-...).

### Verlauf
* call_1 bis call_6 fortlaufend vergeben, keine Dup-IDs (Fehlerbild 2 nicht aufgetreten). Das ist eine Beobachtung ueber sechs Calls, kein Beleg.
* Kein nested powershell -Command, shell_policy nicht ausgeloest (Fehlerbild 8 nicht aufgetreten).

### Fehlerbild 14 (Shell-Raten) trat erneut auf
* call_1: find . -iname 'quest.md' 2>/dev/null | head -20 unter PowerShell. Ergebnis exit_code=1, Meldung: Ein Teil des Pfades C:\dev\null konnte nicht gefunden werden.
* Das Brain hat Unix-Syntax geraten, obwohl PowerShell die Shell ist. Erst call_2 mit Get-ChildItem lief. Damit ist die Fix-Idee aus Eintrag 3 (ein Satz im System-Prompt: bash ist unter Windows PowerShell, kein /dev/null, kein head) weiter offen.
* Signatur danach weg: erster bash-Call mit find, 2>/dev/null oder head und exit 1.

### Fehlerbild 17 (Abschneiden ohne Lesehinweis), Truncate-Marker-Signatur
* call_5: read tagebuch.md (23629 Bytes laut Get-ChildItem). Im Ergebnis stand mitten im Text der Marker: ...[truncated; 15509 Zeichen weggelassen - fuer Browser-Composer]
* Gekuerzt wurde nach Eintrag 3 bei Fehlerbild 17. Sichtbar blieben nur rund 8k Zeichen, das passt zum Observation-Truncate (~8k) aus Eintrag 2.
* Der Marker nennt nur die Zahl der weggelassenen Zeichen. Er sagt nicht, wie man den Rest liest (Offset, Zeilenbereich) und nennt die Gesamtzeilen nicht. Das Brain muss selbst auf Tail-Reads per Bash kommen. Ich habe es mit call_6 geloest: Get-Content, Select-Object -Skip.
* Praktische Folge: Eintrag 4 bis 6 sind mir nur teilweise bekannt. Wer nur den ersten Teil sieht, hat kein Signal, dass der neueste Eintrag fehlt.
* Herkunft des Markers weiter unbekannt (Eintrag 3 offen). Der Text fuer Browser-Composer spricht dafuer, dass die Kuerzung beim Einspeisen der Observation in den Composer passiert und nicht im read-Tool.
* Fix-Idee: Marker um Gesamtzeilen und Lesehinweis erweitern, z. B. Rest per bash mit Skip/First lesen, und bei read-Ergebnissen den neuesten Teil (Dateiende) bevorzugen.
* Signatur danach weg: Marker ohne Lesehinweis, oder Brain liest nach Marker nicht den Rest nach.

### Side Quest B, Ergebnis (13:14)
* edit: Eintrag 10 angehaengt, Ersetzung ab Zeile 240, Datei danach 271 Zeilen.
* write: dogfood-write-probe.txt mit 119 Bytes und 4 Zeilen angelegt (call_8), Inhalt per Get-Content bestaetigt, per Remove-Item geloescht, Test-Path danach False (call_9).
* Kein shell_policy-DENY, kein Timeout-Limit, kein Workspace-Root-Problem, weil alle Pfade unter webagent-rs lagen.

### Side Quest C, Ergebnis (13:15)
* Kurze Follow-ups (nach call_7, call_8, call_9): Absenden aus Sicht des Brains jeweils ohne Fehler, der naechste Turn kam an. Kein Fehlerbild 5, 6 oder 8. Das heisst nicht, dass die Logs sauber sind: Das Session-Log habe ich noch nicht abgeglichen (Side Quest E).
* Langer Submit (call_10): Get-Content -Tail 120 auf tagebuch.md, Zeilen 152 bis 271 angefordert. Die Observation kam an, das Absenden der grossen Observation hat also geklappt.
* Truncate-Marker trat wieder auf, diesmal am Ende des Ergebnisses: [truncated; 3674 Zeichen weggelassen - fuer Browser-Composer]. Sichtbar endete der Text mitten im Satz in Nachtrag Build (Hinweis: WinLibs mingw64\bin mu...). Eintrag 9, mein Eintrag 10 und der Pflegehinweis kamen damit nicht an. Das ist aus der Reihenfolge der Datei geschlossen, nicht einzeln geprueft.
* Neue Beobachtung zu Fehlerbild 17: Die Kuerzung behaelt den Anfang des Ergebnisses und schneidet das Ende ab. Ein Tail-Read hilft damit nicht, er verliert genau die neuesten Zeilen. Das widerlegt die Fix-Idee oben (Dateiende bevorzugen) nicht, zeigt aber, dass der Rat Get-Content -Tail allein nicht reicht. Besser: Rest in kleinen Bloecken lesen (Skip/First, unter ca. 6000 Zeichen) oder nur gezielt Zeilenbereiche holen.
* Herkunft: Der Marker erscheint in meinen Tool-Ergebnissen, steht laut Eintrag 5 aber in keiner Quelldatei unter webagent-rs. Das spricht weiter fuer eine Stelle ausserhalb des durchsuchten Codes (Chat-Pfad beim Einspeisen in den Composer). Offen.
* Signatur danach weg: Marker ohne Lesehinweis. Zusaetzlich sollte der Marker die Gesamtzeilen und einen Hinweis auf Skip/First nennen.

### Side Quest D, Ergebnis (13:16)
* Folgefrage ohne Tool: SHA-256 und Pfad des Temp-Builds korrekt aus dem Kontext genannt (Team bestaetigt 13:16).
* Einschraenkung: Das war Kontext im selben Provider-Thread, kein Neustart. Ob Continue ueber die session_url nach einem Neustart Vorwissen traegt (Echo vs. echter Kontext), ist nicht getestet. Den passenden Aufruf kenne ich nicht, er wird nicht geraten.

### Side Quest E, Ergebnis (13:17)
* Log dieses Laufs: 20261207-131035-chat-claude-34572.log, 141 Zeilen. session_url steht in L7 und L8 (https://claude.ai/chat/9d437f8b-...), Side Quest A ist damit auch im Log belegt.
* Katalog-Abgleich (call_12, call_13): keine Treffer fuer send_phase, status error, renderer_unresponsive, bereits ausgefuehrt, shell_policy, circuit_open, max_rounds. Chat-Zeilen, die bei einem breiteren Muster mittrafen, enthielten nur meinen eigenen Text ueber den Marker. Der Lauf ist bis 13:17 in diesen Mustern sauber.
* Tool-Calls call_1 bis call_12: je pending, running, ok, IDs lueckenlos, keine Dups (Fehlerbild 2 in 12 Calls nicht aufgetreten).
* Fehlerbild 15/16 bestaetigt: Alle vier final-Events, die ich gesehen habe (L36, L73, L103, L128), beginnen mit 'Claude hat geantwortet:'. In L36 und L103 steht nach der ersten Antwortzeile eine Thinking-Zeile doppelt ('Suche in tagebuch.md abgeschlossen, quest.md gefunden.' bzw. 'Wrapping up the follow-up test round'), danach folgt der volle Text nochmal. Gesehen habe ich nur die ersten rund 240 Zeichen, die Laenge (chars 1262 und 1941) passt zur Verdopplung. Was der Nutzer im Fenster sieht, ist damit nicht belegt, nur das Log.

### Neue Fehlerbilder (Nummern 29 und 30, falls nicht schon vergeben, ich kenne den Katalog nicht komplett)
29. Nonzero-Exit steht als phase ok: call_1 steht im Log mit detail 'exit 1: find ...' und phase ok. Fehlerbild 14 ist damit per phase nicht filterbar. Fix-Idee: exit_code als eigenes Feld, phase nur bei exit 0 ok. Signatur danach weg: Tool-Zeile mit detail 'exit N' (N ungleich 0) und phase ok.
30. Kuerzung nicht im Log: call_5 steht mit '23445 chars' ok, im Chat kamen aber nur rund 7936 Zeichen an (23445 minus 15509 weggelassen, gerechnet, passt zu TUI-Default 8000 aus Eintrag 5). Im Log steht kein Event zur Kuerzung. Fix-Idee: Event mit original_chars, kept_chars und Ort der Kuerzung loggen. Signatur danach weg: Kuerzung nur im Chat sichtbar, nicht im Log.

### Marker-Suche (call_14)
* Ueber crates (rs, json, toml, md) mit 'weggelassen|Browser-Composer': 7 Treffer, keiner ist der Marker. relay.rs:265 ist ein Doc-Kommentar zu Dateien, die vor dem Senden an den Browser-Composer gehen. Das bestaetigt Eintrag 5 mit einem zweiten Muster.
* Herkunft weiter offen. Ungeprueft: Der Marker wird ausserhalb des durchsuchten Codes gesetzt (andere Dateitypen oder Verzeichnisse, Bridge-Skript, oder im Wrapper um die Tool-Ergebnisse).

### Side Quest G, Ergebnis Marker-Herkunft (13:19, call_16)
* Temp-Build-EXE (SHA 4BA9ACEE...ED46E, nur lesend, als Latin-1 gelesen): 'Browser-Composer]' und 'Zeichen weggelassen' kommen nicht vor, erster Index jeweils -1. Beide Muster sind reines ASCII, der Befund gilt also fuer UTF-8-Strings in der EXE.
* Dateien unter webagent-rs ausserhalb von target, crates und .git (unter 2 MB): einziger Treffer auf 'Browser-Composer]' ist tagebuch.md, also meine eigenen Eintraege. Kein Quelltext, kein Skript, keine Config.
* Schluss: Der Marker wird weder vom Temp-Build noch von etwas im durchsuchten Workspace erzeugt. Er entsteht an einer Stelle, die ich nicht gesehen habe.
* Ungeprueft: (a) die laufende Produktiv-EXE unter spielewiese (kann eine aeltere Version mit dem Marker sein), (b) die Schicht, die Tool-Ergebnisse vor dem Einspeisen in den Composer zusammenbaut. Zu (b) habe ich nur Indizien, keinen Beleg.
* Folge fuer F: Ein Fix an bounded_observation (actions.rs) wuerde diesen Marker vermutlich nicht treffen. Erst Herkunft klaeren, dann Fix. Signatur danach weg: Marker ohne Lesehinweis.

### Side Quest H, Produktiv-EXE und Git (13:20-13:22, call_18, call_19)
* Produktiv-EXE spielewiese/webagent.exe (10065408 Bytes, 07.12. 08:14:01), nur lesend, als Latin-1 gelesen: Der Marker steht drin. 'Zeichen weggelassen' bei Index 9183119, 'Browser-Composer]' bei 9183148. Der Marker 'Ausgabe gekuerzt' (bounded_observation) steht dort nicht.
* Nachbarstrings des Markers: 'read:', 'stderr:', 'exit_code=', 'timed_out=true', 'ok: ', 'exit ', '[Client-Werkzeug-Ergebnis] [tool_call_id: ' und 'WEBAGENT_SHELL_ST...'. Platzhalter und Gedankenstrich habe ich nur als Punkte gesehen. Lesart: Das ist der Code, der Tool-Ergebnisse fuer den Composer zusammenbaut. Aus Nachbarstrings gelesen, nicht aus Quelltext belegt.
* Repo: git log --all -S'fuer Browser-Composer]' ohne Treffer, git grep im Arbeitsbaum ohne Treffer (Branch fix/shell-envelope-trailing-ui-footer, HEAD 5a9fa9d). Einschraenkung: nur lokal bekannte Branches, und der Aufruf endete mit timed_out=true (siehe Fehlerbild 31). Die Ausgabe kam vollstaendig an, git log -S lief vor den spaeteren Befehlen und war daher wahrscheinlich fertig, belegt ist das nicht.
* Hypothese: Die Produktiv-EXE wurde aus einem Stand gebaut, der den Marker enthaelt und im Repo-Verlauf nicht vorkommt (nicht committet, anderer Checkout, oder entfernt). Pruefen: git status, Reflog, STATUS_LIVE.md, Build-Skript.
* Folge fuer Fehlerbild 17: Die Kuerzung stammt aus der Produktiv-EXE, nicht aus dem Temp-Build (SHA 4BA9...ED46E). Ein Lauf mit dem Temp-Build sollte den Marker nicht erzeugen. Test steht aus, kein Deploy.

### Neues Fehlerbild 31 (Nummer ungeprueft, Katalog nicht komplett bekannt)
31. Sentinel im Tool-Ergebnis plus falsches timed_out: Das Ergebnis von call_19 endet mit '__W2T_DONE_..._-1__' und 'timed_out=true', obwohl die Ausgabe vollstaendig war. Der Aufruf lief rund 2 Minuten, passend zu timeout 120. Vermutung, ungeprueft: Select-Object -First 15 auf git branch -a beendet die Pipe frueh, git haengt weiter. Fix-Idee: Sentinel aus dem Ergebnis entfernen, Hinweis 'Ausgabe vollstaendig, Prozess nicht beendet' statt nacktem timed_out. Signatur danach weg: __W2T_DONE im Tool-Ergebnis.

### Offen (selbst erfundene Side Quests laut neuer Regel)
* I Herkunft Produktiv-EXE: git status, Reflog, STATUS_LIVE.md lesen, ohne Select-Object -First auf git-Ausgabe.
* F-Start: exit_code als eigenes Feld im tool-Event (Signatur 29) und Kuerzungs-Event (Signatur 30), erst nach Klaerung, wo der Chat-Pfad im Quelltext liegt.
* G Marker-Herkunft: Temp-Build-EXE nur lesend nach 'Browser-Composer]' durchsuchen, danach Verzeichnisse ausserhalb von crates.
* F Fix-Vorschlag: exit_code im tool-Event (Signatur 29), Kuerzungs-Event (Signatur 30), Marker mit Gesamtzeilen und Lesehinweis (Fehlerbild 17).

---


### Nachtrag Failover (Team, 13:24)
* Claude PID 34572: nach Tool-Follow-up (call_22 Remap) `ABSENDEKNOPF_DEAKTIVIERT` / `send_phase=submit` � Failover ChatGPT.
* Vorher stark: Marker nur in Produktiv-EXE (nicht Temp-Build SHA 4BA9�); Fehlerbilder 29�31 notiert.

---


### Nachtrag Failover (Team, 13:26)
* ChatGPT PID 41244: Nav-Timeout `https://chatgpt.com/` (WebView eingefroren) � Failover DeepSeek.

---


### Nachtrag Failover (Team, 13:27)
* DeepSeek PID 43356: Nav-Timeout `chat.deepseek.com` � WebView-Freeze-Muster wie ChatGPT. Failover Qwen nach WebView-Cleanup.

---


### Nachtrag Failover (Team, 13:29)
* Qwen PID 43108: Nav-Timeout `chat.qwen.ai` � gleiche WebView-Freeze-Signatur. ChatGPT/DeepSeek/Qwen hintereinander. Failover Gemini nach laengerer WebView-Pause.

---

## Eintrag 11: Gemini-Lauf 43428, Signaturen #14/#2/#17+#30 & Arbeitsplan (2026-12-07, ~13:30-13:35)

Kontext: Gemini-Session `20261207-133014-chat-gemini-43428.log` (PID `43428`, `session_url` `https://gemini.google.com/app/618b2d4c2a5f0c33`) nach Cleanup/Cooldown und Failover-Kette (`claude` -> `chatgpt` -> `deepseek` -> `qwen` -> `gemini`). Kein Deploy.

### Verlauf & Side Quests A-E
* **Side Quest A (Session & Log):** `session_url` im Log vorhanden und Browser-Sitzung wiederverwendet; keine `send_phase`-Fehler, kein `renderer_unresponsive`, kein `shell_policy`-DENY und kein `circuit_open` im bisherigen Verlauf.
* **Side Quest B/C (Dateien & Tool-Aufrufe):** `read` auf `quest.md` (`2472 chars`) und `tagebuch.md` (`35434 chars`) sowie `bash`-Aufrufe in PowerShell (`;`-Verkettung, kein `&&`) ausgef�hrt.
* **Side Quest D/E (Log- & Katalogabgleich):** Session-Log `20261207-133014-chat-gemini-43428.log` gegen Fehler- und Eskalationsmuster gepr�ft; aktuelle Datei `tagebuch.md` umfasst 260 Zeilen bis Eintrag 10 plus Failover-Nachtr�ge.

### Beobachtete Fehlerbilder im Lauf `43428`
* **Fehlerbild 14 (Shell-Raten):** `call_3` nutzte `-maxdepth 3` unter PowerShell (`exit 1`), direkt in `call_4` auf `-Depth 2` korrigiert (`exit_code=0`).
* **Fehlerbild 2 (Dup-ID / Remap):** `call_4` wurde erneut aufgerufen und auf `call_4__2` abgebildet (`id-remap call_4->call_4__2`).
* **Fehlerbild 17 & 30 (Truncate ohne Lesehinweis / ohne Log-Event):** `call_5` (`Get-Content tagebuch.md -Tail 120`) wurde im Ergebnis gek�rzt (`[truncated; 5134 Zeichen weggelassen - fuer Browser-Composer]`), ohne dass im Session-Log ein Truncate-Event mit `original_chars` / `kept_chars` oder Quelle erscheint.

### Naechste Schritte (ohne Deploy)
* **Side Quest I & Marker-Herkunft:** `git status`, Reflog, `STATUS_LIVE.md` sowie verbleibende Pfade/Binaries lesend pr�fen.
* **Side Quest F:** Gezielte Fix-Entw�rfe und Tests f�r `exit_code` als eigenes Feld (#29), Truncate-Log-Event (#30) sowie Gesamtzeilen + Lesehinweis im Truncate-Marker (#17) auf einem Arbeitsbranch vorbereiten, danach eigene Folge-Quests.

---

### Nachtrag Failover (Team, 13:39)
* Gemini PID 43428: nach call_1..10 erfolgreichen Tools ploetzlich Text-Verweigerung „No local bash or filesystem tools…“ (falsche Tool-Verweigerung). Korrektur-Inject blieb ohne final (Hang ab 13:37:57). Failover Kimi.
* Neu als Fehlerbild 32 merken: Provider behauptet fehlende Tools trotz laufender Tool-Loop in derselben Session.

---


### Nachtrag Failover (Team, 13:41)
* Kimi PID 37164: erster Turn + Tools ok (session_url), Follow-up `Composer-Feld nicht gefunden` (content_check) — gleiches Submit-nach-Tools-Muster. Failover Mistral.

---


### Nachtrag Failover (Team, 13:43)
* Mistral PID 38928: Nav-Timeout `chat.mistral.ai` (WebView). Kette: Claude(ABSENDEKNOPF)→ChatGPT/DeepSeek/Qwen(nav)→Gemini(false no-tools+Hang)→Kimi(Composer)→Mistral(nav). Retry Claude nach hartem WebView-Cleanup.

---


### Nachtrag Pause (Team, 13:46)
* Claude-Retry PID 34732: Nav-Timeout `claude.ai/new` trotz Cleanup+Cooldown. WebView-Freeze jetzt ueber alle Provider (inkl. zuvor produktives Claude/Gemini).
* Dogfood-Runde **pausiert**: keine weiteren Failovers, bis WebView/Host wieder navigiert. Offene Arbeit bleibt I/F/J/K/L + Fehlerbild 32.

---


### Nachtrag Failover (Team, 14:30)
* Gemini PID 42736: nach call_1..8 erfolgreichen Tools zweimal harte Verweigerung „nur ein Sprachmodell“ (Fehlerbild 32-Variante). Korrektur wirkungslos. Failover DeepSeek.

---


### Nachtrag Failover (Team, 14:34)
* DeepSeek PID 8984: nach call_3 Submit `Composer enthaelt nur 0 von 401 Zeichen` (Eingabe nicht uebernommen). Failover Qwen.

---


### Nachtrag Failover (Team, 14:36)
* Qwen PID 42340: Nav-Timeout `chat.qwen.ai`. Failover ChatGPT nach Cleanup.

---


### Nachtrag Pause (Team, 14:38)
* Neuer Lauf: Claude nav → Gemini Fehlerbild 32 → DeepSeek Composer 0/401 → Qwen/ChatGPT nav. WebView erneut systemisch tot. Dogfood **pausiert** (kein weiteres Failover). Offen: I/F/J/K/L.

---


### Nachtrag Failover (Team, 17:45)
* DeepSeek PID 44528: erster Turn ok, dann Bash-Timeout-Policy (20000s>600s) + Submit `Composer 0 von 562`. Failover Qwen.

---


### Nachtrag Failover (Team, 17:50)
* Qwen PID 44260: A ok + Homoglyph-Artefakte in Antwort; Follow-up-Submit `kein Absende-Beweis` (Text im Composer). Failover ChatGPT.

---


### Nachtrag Failover (Team, 17:53)
* ChatGPT PID 44248: `session_url` ok, dann read auf falschem Pfad `C:/Users/storax/...` (Workspace-Root-Bug), Follow-up `kein Anmelde-Nachweis`. Failover Kimi.

---


### Nachtrag Failover (Team, 17:56)
* Kimi PID 42036: Tools ok (quest/tagebuch), Follow-up `Composer-Feld nicht gefunden`. Failover Mistral.

---


### Nachtrag Failover (Team, 17:58)
* Mistral PID 44724: nach `Sitzung bereit` schon `send_phase=insert: Composer-Feld nicht gefunden` (erster Turn). Failover Z.ai.

---


### Nachtrag Pause (Team, 18:00)
* Abend-Lauf: DeepSeek/Qwen kurz produktiv, dann Submit/Composer-Kette (Kimi/Mistral Composer, ChatGPT storax+Login, Z.ai nav). Dogfood **pausiert**. Offen: B/I/F/J/K/L + Workspace-Root `storax` vs `lonov`.

---


### Nachtrag Failover (Team, 21:43)
* Qwen PID 47408: Tools ok (quest/tagebuch + Tail), Follow-up `kein Absende-Beweis`. Failover ChatGPT.

---

## Eintrag 12: Dogfood-Lauf claude, Session 20261209-071523-chat-claude-62332, Befundliste mit Ursache und Fix (2026-12-09, 07:15-07:35)

Auftrag vom Nutzer: alle aufgefallenen Issues dokumentieren (was, warum, empfohlener Fix), danach in einem zweiten Schritt per Sub-Prozess testen. Anlass: seit ca. 12 h tritt gehaeuft auf, dass nach Enter das WebView-Fenster mit dem Chat aufgeht, ohne Mausbewegung ein Timeout droht und erst nach einer Mausbewegung das Fenster refresht und die Bridge tippt.

Lesart: Nummern sind nur Vorschlaege (hoechste belegte Nummer im Tagebuch: 32, der Katalog hat Luecken). **Befund** = im Log oder Tool-Ergebnis belegt, **Hypothese** = plausibel, noch nicht getestet. In diesem Eintrag wurde nichts am Code, an der Produktiv-EXE oder an Konfigurationen geaendert.

### Uebersicht
| Nr. | Prio | Signatur | Status |
|---|---|---|---|
| 33 | P1 | Kaltstart-Stall ohne Fehlermeldung (Mausbewegung noetig) | Befund, Ursache offen |
| 34 | P1 | Client-Werkzeuge ohne Beschreibung | Befund |
| 35 | P2 | Extraktion uebernimmt UI-Fremdtext der Antwortseite | Befund |
| 36 | P2 | Zwei quest.md/tagebuch.md, Workspace-Root und Shell-cwd verschieden | Befund |
| 37 | P2 | Shell-Ausgabe nicht UTF-8 (Ersatzzeichen, '?') | Befund, Ursache wahrscheinlich |
| 38 | P3 | api-serve-Bridge endet ohne Stop-Eintrag | Beobachtung |
| 39 | P3 | id-Hinweis im Turn statisch ('call_2, call_3') | Befund |
| 40 | P3 | edit-Schema mit doppelten Parameternamen | Befund |
| 41 | P3 | Health-Polls ueberdecken relevante Logzeilen | Befund |
| - | P3 | Tagebuch-Struktur (kein echter Katalog) | Befund |

### 33 Kaltstart-Stall ohne Fehlermeldung
* **Beleg** (jsonl der Session): 07:15:36 Nachricht gesendet, 'Browser-Sitzung wird einmalig gestartet...'; 07:16:10 'Sitzung bereit; Eingabe wird gesendet...' (34 s, dazwischen keine Logzeile, kein Fehler); 07:16:14 erste Antwortzeichen. Zweiter Turn: 07:18:50 'Bestehende Browser-Sitzung wird wiederverwendet...', 07:18:52 schon Antwort, kein Stall. Nutzer: ohne Mausbewegung geht es nicht weiter.
* **Einordnung:** gleiche Wirkung wie Fehlerbild 3 (`renderer_unresponsive`, Meldung in `surface.rs:206` empfiehlt selbst 'move mouse'), aber diesmal still: keine Fehlerzeile, nur Latenz; bei laengerem Warten Timeout.
* **Warum (Hypothesen):** (a) Chromium drosselt das frisch geoeffnete, nicht aktive Fenster: im Code gefunden wurde nur `--disable-renderer-backgrounding` (`page_ops.rs:47`); `--disable-backgrounding-occluded-windows` und `--disable-background-timer-throttling` wurden nicht gesucht. (b) Fenster wird offscreen geparkt, wenn `WEBAGENT_KEEP_WINDOWS_VISIBLE` fehlt (`browser_pool.rs:426`, `webview_reveal.rs:34`); gesetzt wird es nur im Launcher (`launcher.rs:438`, `:457`) oder von Hand (Playbook). Ob es im Lauf 62332 gesetzt war, ist unbekannt. (c) Fokus: `SetForegroundWindow` wird in `window.rs:78/102` aufgerufen, das Ergebnis wird nicht geloggt; Windows verweigert das oft ohne vorherigen Input.
* **Empfohlener Fix:** 1) Phasen-Logging im Startpfad (Fenster erstellt, Navigation fertig, Composer gefunden) je mit Zustand sichtbar/Vordergrund/verdeckt/offscreen. 2) Die zwei fehlenden Flags testweise setzen. 3) Start-Watchdog: kommt nach ca. 10 s kein CDP-Lebenszeichen, einmal aktiv wecken (Fenster nach vorn, Fokus, minimaler Input-Event ans WebView statt an die Maus) und das loggen. 4) Pruefen, ob `chat` das Sichtbar-Flag ueberhaupt bekommt.
* **Signatur nach Fix:** Luecke zwischen 'Browser-Sitzung wird einmalig gestartet' und 'Sitzung bereit' bleibt ohne Mausbewegung im Sekundenbereich; Phasenzeilen im Log; kein `renderer_unresponsive` nach Kaltstart.

### Korrektur zu 33 (07:40, nach Lesen von launcher.rs, page_ops.rs und der Prozessumgebung)
* **Hypothese (b) ist widerlegt:** Der Launcher-Button startet den Chat mit `WEBAGENT_KEEP_WINDOWS_VISIBLE=1`, `WEBAGENT_USE_SHARED_BROWSER=0`, `WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS=45000` und `WEBAGENT_BROWSER_NAV_TIMEOUT_MS=60000` (`launcher.rs`, `spawn_chat`). Die Umgebung des laufenden Chats (PID 62332) bestaetigt das. Das Fenster wird also nicht offscreen geparkt.
* **Die Aussage 'zwei Flags fehlen' war falsch:** `page_ops.rs` setzt bereits `--disable-backgrounding-occluded-windows`, `--disable-background-timer-throttling`, `--disable-renderer-backgrounding` und `--disable-features=...CalculateNativeWinOcclusion`. Mein Grep suchte nur nach einem der Flags und fand deshalb nur eine Zeile. Die Flags muessen nicht erneut getestet werden.
* **Bekanntes Symptom im Code:** Ein Kommentar in `page_ops.rs` (beobachtet 2026-08-11) beschreibt, dass Fenster erst nach Minimieren/Maximieren in Gang kamen, und dass die Flags das Throttling nur reduzieren. Das ist dasselbe Muster wie Fehlerbild 33, also bekannt und nur teilweise behoben.
* **Neue Lesart:** Der Stall von 34 s liegt unter RECV 45 s und NAV 60 s, wird also von keinem Timeout abgefangen; wer nichts tut, laeuft in den Timeout. Offen ist, ob das Fenster nicht rendert (Compositor/Fokus) oder die Seite (Claude.ai/Cloudflare) langsam startet. Unterscheidung: waehrend des Stalls per CDP `Runtime.evaluate` (document.visibilityState, document.hasFocus()) und `Page.captureScreenshot` pruefen.
* **Neue Fix-Kandidaten statt Flags:** aktiv wecken mit `Page.bringToFront`, `Emulation.setFocusEmulationEnabled(true)` und einem ShowWindow-/SetWindowPos-Nudge (das tut die Maus de facto); Ergebnis jeweils loggen. Phasen-Logging bleibt Fix 1.
* **Nebenbefund zu 38:** `stop_api_serve_bridge` im Launcher beendet die Bridge beim Chat-Start; um 07:16:19 startet ein neuer api-serve (PID 46444, Elternprozess 64256), ca. 9 s nach Ende des Stalls. Erklaert die fehlende Stop-Zeile, ist aber nicht die Stall-Ursache (Shared-Browser ist aus).

### Befund zu 33, Ursache eingegrenzt (07:42): kein Wake im Startpfad
* **Wo der Stall liegt:** Die Logzeilen 'Browser-Sitzung wird einmalig gestartet' und 'Sitzung bereit' stammen aus `repl/pool.rs` (Zeilen 353 und 388). Dazwischen laufen nur `backend.start()` und `backend.ensure_ready()`.
* **`start()`** (`browser/backend.rs`, ab Zeile 324, ohne Shared-Pool): `WebViewRuntime::launch`, `open_page`, dann `driver.navigate(url, nav_timeout)` (blockierend, Limit 45/60 s aus dem Launcher). Kein `wake_renderer` in diesem Pfad.
* **`ensure_ready()`** (Zeile 405): Schleife aus `dismiss_consent()`, `session_state()` (eval '1', Cloudflare-Pruefung, `login_button`, `is_logged_in`) und 1,5 s Pause, bis Ready. Ebenfalls kein `wake_renderer`.
* **Wo es sonst aufgerufen wird** (grep ueber `crates`): vor jedem Senden (`send/attach.rs`, `send/submit.rs`, `composer.rs`, `click_first`, `click_visible_real`) und in beiden Wartephasen von `wait_response_streaming_with_cancel` (alle 3 Polls, ca. 0,9 s), dazu `ensure_renderer_responsive`. Der Doc-Kommentar in `surface.rs` nennt genau unser Symptom: Chromium kann das Zeichnen und vertrauenswuerdige Eingaben einfrieren, bis es eine echte Zeigerbewegung sieht; der Nudge ist ein CDP-`move_pointer` auf (1,1)/(2,2).
* **Schluss:** Der Mechanismus gegen das Mausproblem ist vorhanden, laeuft aber erst ab dem Senden. In der Startphase (Seite laden, Anmeldestatus pruefen) wird nicht geweckt. Das passt zum Log: Stall vor 'Sitzung bereit', danach laeuft alles; Turn 2 mit laufender Sitzung hat keinen Stall.
* **Noch nicht belegt:** Ob der Stall in `navigate` (Ladeereignis kommt nicht) oder in `ensure_ready` (Zustandspruefung kommt nicht auf Ready) liegt. Unterscheidung: Phasenzeilen vor und nach `navigate` loggen.
* **Empfohlener Fix (klein, ohne Deploy):** In `ensure_ready()` am Schleifenanfang `self.wake_renderer()` und bei Ablauf einer kurzen Frist `ensure_renderer_responsive()` aufrufen; `navigate` nach dem Oeffnen der Seite einmal wecken und waehrend des Wartens periodisch (ca. alle 1 s) nudgen, soweit der Driver das erlaubt. Zeitstempel fuer 'navigate fertig' und 'Ready' loggen.
* **Signatur nach Fix:** Abstand 'einmalig gestartet' bis 'Sitzung bereit' ohne Mausbewegung im Bereich einiger Sekunden (Ziel: unter 15 s), kein `renderer_unresponsive` nach Kaltstart.
* **Status (08:05):** Hypothese aus Code-Lesung. Patch liegt auf Branch `fix/ensure-ready-wake-renderer` (nicht committet): `wake_renderer()` am Anfang jeder `ensure_ready`-Runde plus Fortschrittszeile, neuer Test `ensure_ready_wakes_renderer_in_startup_loop`. Rot-Gruen belegt (Test faellt ohne Fix, laeuft mit Fix), alle 6 Tests von `wake_renderer_tests` gruen. Kaltstart-Statistik aus 12 Chat-Sessions seit 07.12.: min 4 s, Median 37 s, max 88 s, 8 von 12 mindestens 15 s, mehrere Brains betroffen. Messlauf mit Patch fehlt noch. Build-Hinweis: MSVC-`link.exe` fehlt, Build geht mit `cargo +stable-x86_64-pc-windows-gnu` und `CARGO_TARGET_DIR` im Temp-Ordner. Uebergabe an einen Nachfolger: `uebergabe-fehlerbild-33.md`.

### 34 Client-Werkzeuge ohne Beschreibung
* **Beleg:** In `[Client-Werkzeuge]` dieses Laufs haben read, bash, edit, write durchgehend `description` leer, ebenso alle Parameter.
* **Warum:** Das Brain kann nicht wissen, dass `bash` PowerShell ist (Fehlerbild 14, Shell-Raten), dass Timeouts max. 600 s sein duerfen (Policy-Fail), dass read/write nur unter `webagent-rs` arbeiten (Fehlerbild 36), dass read kein offset/limit hat und lange Ergebnisse abgeschnitten werden (Fehlerbild 17). Das sind genau die Wiederholungsfehler im Katalog.
* **Empfohlener Fix:** Beschreibungen fuellen: Shell = PowerShell 5, `;` statt `&&`, timeout <= 600; Workspace-Root; Abschneidegrenze und Hinweis, in Bloecken zu lesen; Pfade relativ zum Root.
* **Signatur nach Fix:** weniger `shell_policy`-DENY und Unix-Syntax-Fehler (exit 1) in neuen Laeufen.

### 35 Extraktion uebernimmt UI-Fremdtext
* **Beleg:** Der Endtext des ersten Turns (699 Zeichen) beginnt mit 'Claude hat geantwortet: ' plus erstem Satz, danach folgt die Antwort nochmal von vorn (erster Absatz doppelt) und am Ende steht ein loses 'jetzt' (vermutlich Zeitstempel-Label der Oberflaeche). Im zweiten Turn enthalten die `assistant_partial`-Zeilen Statusmeldungen der Oberflaeche: 'Claude denkt nach', 'Erinnerung gelesen', 'Aktualisiert Erinnerung', '5 Sek.', teils mit Denk-Ueberschriften.
* **Warum:** Selektor greift Screenreader-/Statusknoten mit (`selectors/claude.json`). Zudem liegt die Datei zweimal vor (`playground/ressources/selectors/` und `crates/webagent-core/selectors/`, beide 4330 Byte): Drift-Risiko.
* **Empfohlener Fix:** Auf den Inhaltsknoten der Antwort einschraenken; Label-Praefix und Statusmuster filtern; Endtext gegen Partials entdoppeln; Status- und Denkzeilen nicht ins jsonl schreiben (Rauschen, Datenschutz). Beide Selector-Dateien auf eine Quelle zusammenfuehren. Die jsonl dieser Session taugt als Fixture fuer einen Rot-Gruen-Test.
* **Signatur nach Fix:** Endtext ohne 'Claude hat geantwortet:'-Praefix, ohne doppelten Absatz, ohne 'jetzt'.

### 36 Zwei Kopien von quest.md/tagebuch.md, zwei Roots
* **Beleg:** Neben dem echten `webagent-rs/tagebuch.md` (460 Zeilen) liegt `spielewiese/tagebuch.md` (8 Zeilen, 08.12. 04:12) und `spielewiese/quest.md` (786 Byte), per bash angelegt, weil write nur unter `webagent-rs` schreibt (so steht es in der Kopie). read auf die Root-Kopien: 'Dateipfad liegt ausserhalb des Workspace-Roots'. bash-cwd ist `spielewiese`, read/write-Root ist `webagent-rs`: derselbe relative Pfad `tagebuch.md` trifft je nach Tool eine andere Datei. Mir selbst passiert (call_15 las den Root-Stub).
* **Warum:** Die Quest sagt 'Such tagebuch.md': der erste Treffer ist der falsche.
* **Empfohlener Fix:** Root-Dateien durch eine Hinweiszeile 'Echtes Tagebuch: webagent-rs/tagebuch.md' ersetzen (nicht ohne Freigabe loeschen); bash-cwd = Workspace-Root; Fehlermeldung von read nennt den naechsten gueltigen Pfad.
* **Signatur nach Fix:** kein 'ausserhalb des Workspace-Roots' bei quest/tagebuch; neue Eintraege landen nur noch in einer Datei.

### 37 Shell-Ausgabe nicht UTF-8
* **Beleg:** Ergebnisse von bash zeigen Umlaute und Gedankenstriche als Ersatzzeichen und Pfeile als '?' (Ueberschrift 'Failover Claude ? ChatGPT ? DeepSeek'), auch mit `Get-Content -Encoding UTF8`.
* **Warum (wahrscheinlich):** Konsolen-Ausgabe in Windows-1252 statt UTF-8; die Datei selbst ist vermutlich in Ordnung. Folge: Agenten schreiben in neueren Eintraegen ASCII-Ersatz ('Eintraegen').
* **Empfohlener Fix:** Beim Start der Shell `[Console]::OutputEncoding` und `$OutputEncoding` auf UTF-8 ohne BOM setzen; vorher mit `[Console]::OutputEncoding` pruefen.
* **Signatur nach Fix:** keine Ersatzzeichen in Tool-Ergebnissen.

### 38 api-serve-Bridge endet ohne Stop-Eintrag
* **Beleg:** `api-serve-auto-37872` (Start 00:17:37, `--timeout-secs 180`) loggt alle 5 min `/health` und `/v1/models`; letzte Zeile 07:11:10, der Poll um 07:16:10 fehlt, kein Shutdown-Eintrag. Chat-Session 62332 startete 07:15:23, ein neuer `api-serve-auto-46444` beginnt 07:16:19. Passt zur Playbook-Aussage, dass der Chat-Start die Bridge stoppt.
* **Offen:** Ob der Stopp mit Fehlerbild 33 zusammenhaengt, ist unklar (Stall endete 07:16:10, neuer Prozess 07:16:19).
* **Empfohlener Fix:** Stop und Start mit Grund loggen ('gestoppt durch chat-Start pid N').
* **Signatur nach Fix:** jede Bridge-Session endet mit Shutdown-Zeile und Grund.

### 39 id-Hinweis im Turn statisch
* **Beleg:** Jeder Folge-Turn endet mit 'weiterzaehlen: call_2, call_3, ...', unabhaengig vom Stand (hier schon call_24). Wortwoertlich befolgt waere das ein Duplikat (Fehlerbild 2). In diesem Lauf bis call_24 kein Duplikat, weil mitgezaehlt wurde.
* **Empfohlener Fix:** Dynamisch 'naechste freie id: call_N' ausgeben.

### 40 edit-Schema mit doppelten Parameternamen
* **Beleg:** `edit` kennt `oldText`/`newText` und `old_string`/`new_string`, alle optional (required nur `path`).
* **Empfohlener Fix:** Ein Paar als required, das andere intern als Alias mappen; klare Fehlermeldung bei fehlendem Paar.

### 41 Health-Polls ueberdecken relevante Logzeilen
* **Beleg:** `api-serve-auto-37872.log` (15 KB) besteht fast nur aus den 5-Minuten-Polls (ca. 576 Zeilen pro Tag); die relevanten Zeilen (03:42 und 03:47 `POST /v1/chat/completions`, 'chatgpt: Websuche nicht isolierbar (not_isolatable)') gehen unter.
* **Empfohlener Fix:** Polls auf debug oder nur bei Statuswechsel loggen.
* **Lesehilfe:** Bei laufenden Sessions zeigt `Get-ChildItem` fuer `.log` teils Laenge 0 (Session 62332 um 07:20), obwohl Inhalt da ist; vermutlich Verzeichnisanzeige bei offenen Dateien. Nicht als leer deuten, mit `Get-Content` lesen.

### Tagebuch-Struktur
* **Beleg:** Die Anleitung sagt 'Neuen Eintrag N oben anhaengen', real wird unten angehaengt. Die Team-Nachtraege (Failover/Pause, ca. 90 Zeilen ab Zeile 365) haengen als `###` unter Eintrag 11. Einen Fehlerbild-Katalog als Liste gibt es nicht: Nummern stehen verstreut (per Suche gefunden: 2, 4, 5, 8, 11, 14-17, 19, 20, 23, 24, 31, 32), Eintraege vermerken 'Katalog nicht komplett bekannt'.
* **Empfohlener Fix:** Eigener Abschnitt '## Fehlerbild-Katalog' (Nr., Signatur, Status, Fix/Branch) und '## Supervisor-Log' fuer Nachtraege; Anleitung auf 'unten anhaengen, vor dem Pflege-Abschnitt' angleichen. Die Zusammenfuehrung steht aus (braucht Vollsichtung der 460 Zeilen).

### Offen / naechster Schritt (Test per Sub-Prozess, ohne Deploy)
* **Side Quest M, Kaltstart messen:** `webagent ask --chat --brain claude --message-file ...` je mehrere Laeufe, Maus nicht bewegen, mit und ohne `WEBAGENT_KEEP_WINDOWS_VISIBLE=1`; Zeit zwischen 'Browser-Sitzung wird einmalig gestartet' und 'Sitzung bereit' aus dem jsonl. Danach mit den zwei zusaetzlichen Chromium-Flags in einem Temp-Build.
* **Side Quest N, Tool-Beschreibungen:** Vorschlag als Patch, Wirkung an Fehlerbild 14/17 messen.
* **Side Quest O, Scraper-Filter:** Rot-Gruen gegen das jsonl dieser Session.
* **Randbedingungen:** kein Deploy, Produktiv-EXE nicht tauschen, bei `renderer_unresponsive` nicht spam-retrien, Bridge-Konflikt (Fehlerbild 38) beachten.
* **Fragen an den Nutzer:** Wie wird der Chat gestartet (Launcher oder direkt `webagent.exe chat`)? Ist `WEBAGENT_KEEP_WINDOWS_VISIBLE` in der Umgebung gesetzt?

---

## Wie du dieses Tagebuch pflegst
* Neuen **Eintrag N** oben chronologisch anh�ngen (Datum + was du in den Logs / im Code gesehen hast).
* Bekannte Fehlerbilder in den Katalog einpflegen statt nur Chat-Transcript zu dumpen.
* Keine Secrets, keine Tokens, keine vollst�ndigen Prompt-Inhalte mit Credentials.
* Nach Fixes: kurz notieren, welche Log-Signatur **verschwinden sollte** und ob sie in einem neuen Lauf noch vorkommt.
