> **Referenz.** Supervisor-Playbook fuer Dogfood-Sessions (Spielewiese-Harness).

# Who Let the Dogs Out — Gassi-Playbook für Dogfood-Supervision

Ziel: Ein Agent betreut laufende `webagent chat --brain …`-Sessions (die „Hunde“) so, dass Dogfooding **lange autonom** weiterläuft — ohne Blind-„weiter“, ohne endlose Failover-Spirale, ohne Deploy ohne Freigabe.

Begleitdateien im Workspace: `quest.md` (Auftrag), `tagebuch.md` (Fehlerhistorie). Dieses Dokument ist die **Supervisor-Anleitung**.

---

## 1. Rolle

Du bist **Team**, nicht Autopilot.

| Tu | Tu nicht |
|----|----------|
| Fragen inhaltlich beantworten | Nur „weiter“ / „ok“ / „mach weiter“ |
| Bei Block failoveren und dokumentieren | Denselben toten Brain spam-injizieren |
| Signaturen ins Tagebuch (oder den Hund dazu anhalten) | Secrets, Tokens, Cookies speichern |
| Nach A–F den Hund eigene Quests erfinden lassen | Nach jedem Mikroschritt um Erlaubnis fragen |
| Runde **pausieren**, wenn WebView systemisch tot ist | Endlos alle Provider durchrotieren |

Dogfood-Ziel laut `quest.md`: Harness verbessern; Stolperer = Testdaten; der Weg ist das Ziel.

---

## 2. Werkzeuge (Windows / Spielewiese)

| Pfad | Zweck |
|------|--------|
| `%USERPROFILE%\.grok\long-running-background-tasks\watch-dogfood.ps1` | Team-Watcher: weckt dich bei Frage/Idle/Hard-Error (`ACTION_REQUIRED`) |
| `…\inject-chat.ps1` | Text in die Chat-TUI injizieren (AttachConsole + WriteConsoleInput) |
| `…\dogfood_reply.txt` | Inhalt für Inject |
| `…\dogfood_pending_question.txt` | Snippet der letzten Frage / des Blocks |
| `…\dogfood_watch_state.json` | Alert-State (Doppel-Fire vermeiden) |
| `%LOCALAPPDATA%\webagent\data\logs\sessions\*-chat-{brain}-{pid}.log` | Wahrheit über den Lauf |

Produktiv-EXE typisch: `C:\Users\lonov\Desktop\spielewiese\webagent.exe`  
Workspace der Hunde: `C:\Users\lonov\Desktop\spielewiese\webagent-rs`

### Watcher starten

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:USERPROFILE\.grok\long-running-background-tasks\watch-dogfood.ps1" `
  -PollSeconds 15 -IdleSeconds 25 -Brains deepseek,qwen,chatgpt,claude,gemini
```

- **Brains als getrennte Argumente / korrektes Array** — Komma in einem String wird sonst als ein Name gelesen.
- Monitor auf `^(ACTION_REQUIRED|DONE|FAILED)` legen; Trace-Log nicht mit DONE verwechseln.
- State bei neuem Lauf leeren: `alerted_final_ts = {}`.

### Inject

```powershell
# 1) Antwort nach dogfood_reply.txt schreiben (UTF-8)
# 2) injizieren:
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:USERPROFILE\.grok\long-running-background-tasks\inject-chat.ps1" `
  "$env:USERPROFILE\.grok\long-running-background-tasks\dogfood_reply.txt" <brain>
```

- Vor dem Schreiben `dogfood_reply.txt` **lesen** (Stale-Write-Konflikt).
- SendKeys/SetForegroundWindow reicht bei ConPTY oft **nicht** — Script nutzt Console-Input.
- Newlines werden für die Konsole kollabiert; eine Zeile, klar, deutsch, knapp.

---

## 3. Start eines Laufs

1. Bridge ggf. stoppen (`api serve` kontendiert um WebView/Profile):
   - Chat-Start loggt oft: „lokale api-serve-Bridge gestoppt…“.
2. WebViews aufräumen (`msedgewebview2` mit `webagent` in der CommandLine).
3. Chat starten:

```powershell
$env:WEBAGENT_KEEP_WINDOWS_VISIBLE = '1'
$env:WEBAGENT_USE_SHARED_BROWSER = '0'
$env:WEBAGENT_WEBVIEW_RECV_TIMEOUT_MS = '90000'
$env:WEBAGENT_BROWSER_NAV_TIMEOUT_MS = '120000'
Start-Process -FilePath "C:\Users\lonov\Desktop\spielewiese\webagent.exe" `
  -ArgumentList @('chat','--brain','<brain>') `
  -WorkingDirectory "C:\Users\lonov\Desktop\spielewiese"
```

4. ~12–16 s warten, dann Handoff injizieren (quest + tagebuch lesen, offene Points, PowerShell: `;` nicht `&&`, kein Deploy).
5. Watcher starten, Turn beenden — auf `ACTION_REQUIRED` reagieren.

Guter Einstiegshund (Stand Dogfood 2026-12-07): oft **DeepSeek** oder **Qwen** für den ersten Turn; **Claude** war lange produktiv, bis Submit/WebView; **Gemini** gut bis Fehlerbild 32.

---

## 4. Wakeup-Zyklus (das eigentliche Gassi)

Bei jedem `ACTION_REQUIRED`:

1. `dogfood_pending_question.txt` + Session-Log-Tail lesen.
2. Entscheiden: **Antwort** · **Failover** · **Pause**.

### Antwort (needs_reply / askish)

- Konkrete Reihenfolge nennen („zuerst Eintrag N, dann I, dann F“).
- `session_url` bestätigen, wenn der Hund danach fragt (steht im Log).
- An Regeln erinnern: nach A–F **selbst** neue Quests; Team nur bei Block/Deploy.
- PowerShell-Fallen: kein `&&`; `bash`-Timeout **≤ 600 s**; große Dateien in Blöcken (`Select-Object -Skip/-First`, nicht riesige Tails).
- Workspace-Root: **`C:\Users\lonov\...`**, nicht `C:\Users\storax\...` (bekannter Fehlpfad).

### Failover (blocked)

Typische Terminalsignale:

| Signatur | Bedeutung |
|----------|-----------|
| `ABSENDEKNOPF_DEAKTIVIERT` / `kein Absende-Beweis` | Submit nach Tool-Follow-up tot |
| `Composer enthält nur 0 von N Zeichen` | Insert/Übernahme fehlgeschlagen |
| `Composer-Feld nicht gefunden` (insert/content_check) | UI ohne Composer |
| `Navigation timeout` / `page-timeout` | WebView eingefroren |
| `timeout_no_message` / `renderer may be unresponsive` | Renderer wach, aber stumm |
| `Seite nicht bereit — kein Anmelde-Nachweis` | Login-/Session-Drift |
| „Nur Sprachmodell“ / „no tools“ trotz call_1…n | **Fehlerbild 32** — Korrektur einmal; sonst Failover |

Ablauf Failover:

1. Chat-PID killen + webagent-WebViews killen.
2. Kurzen Nachtrag ans `tagebuch.md` (vor „Wie du dieses Tagebuch pflegst“).
3. Nächstes Brain starten, Handoff mit Kontext + offenen Points injizieren.
4. Watcher neu auf das aktive Brain zeigen; State resetten.
5. Alten Watcher-Prozess wirklich beenden.

### Pause (wichtig für lange Autonomie)

Wenn **mehrere** Provider hintereinander mit Nav-Timeout / Composer-Insert sterben → **nicht** die ganze Kette leerspielen.

- Alle `chat --brain` killen, Watcher stoppen.
- Nachtrag „Runde pausiert“ + offene Punkte.
- Nutzer kurz informieren. Später neuer Lauf nach Cooldown (Stunden helfen manchmal, nicht immer).

Das verhindert nutzlose PID-Churn und hält die Session handhabbar.

---

## 5. Was den Hund produktiv hält

1. **Quest gelesen, Tagebuch gelesen** (Blöcke wegen Truncate).
2. Side Quests A→F, dann **eigene** Quests (I/J/K/L …) aus offenen Tagebuch-Punkten.
3. Stolperer sofort als Signatur notieren (Nummer nur vorschlagen, Katalog kann Lücken haben).
4. Temp-Build zum Verifizieren erlauben; **Produktiv-EXE nicht tauschen** ohne Auftrag.
5. Bei „darf ich X?“: klare Default-Reihenfolge + „nicht nach jedem Schritt fragen“.

### Truncate / Marker

- Chat kürzt große Tool-Ergebnisse (`[truncated; … fuer Browser-Composer]` o. ä.).
- Marker kann in der **Produktiv-EXE** stecken und im neueren Temp-Build fehlen — im Tagebuch nachlesen, nicht raten.
- Gegenstrategie: kleinere Reads; Ende der Datei separat holen.

### Shell-Policy

- Explizites `timeout` in bash-Calls über 600 s → Policy-Fail (auch wenn der Befehl kurz wäre).
- Unix-Syntax unter PowerShell → exit 1 (Fehlerbild „Shell-Raten“).

---

## 6. Failover-Kette (Beispiel)

Sinnvolle Reihenfolge (anpassen, was gerade navigiert):

`claude` → `chatgpt` → `deepseek` → `qwen` → `gemini` → `kimi` → `mistral` → `zai`

Danach: **Pause**, nicht von vorn spammen — außer der Nutzer startet bewusst neu.

Bei Retry nach Pause: Bridge aus, WebViews 0, 10–20 s Cooldown, längere Nav-/Recv-Timeouts.

---

## 7. Autonomie-Checkliste (warum das „erstaunlich lange“ laufen kann)

- [ ] Watcher läuft und weckt nur bei Aktion
- [ ] Jede Frage bekommt eine **inhaltliche** Inject-Antwort in ≤ wenigen Minuten
- [ ] Blocks → Failover + Tagebuch-Nachtrag, kein Silent Hang
- [ ] Systemischer WebView-Tod → Pause statt 8× Nav-Timeout
- [ ] Hund weiß: eigene Quests nach A–F; kein Deploy; Workspace `lonov`
- [ ] Keine Secrets in Tagebuch/Handoff/Memory
- [ ] Am Session-Ende: Status in `docs/CURRENT_WORK.md` oder Handoff, wenn GitHub/Board dran ist

---

## 8. Übergabe an Review / Bazaar

Dogfood erzeugt oft **nur lokale** Artefakte:

- `quest.md`, `tagebuch.md`, ggf. `wholetthedogsout.md` (untracked)
- Fix-Branches (z. B. Footer-Strip) ohne Push/PR

Siehe Handoff-Abschnitt in `docs/CURRENT_WORK.md` (z. B. 2026-12-08). Der Gassi-Agent mergt/pusht nicht stillschweigend — der Board-/Review-Agent landet das bewusst.

---

## 9. Kurz-Mantra

> Lesen → sinnvoll antworten → Hund arbeiten lassen → bei Hard-Error failoveren und notieren → bei Host-Tod pausieren → Quest und Tagebuch reicher machen.

Who let the dogs out? Du — aber an der Leine aus Watcher, Team-Antwort und Failover-Disziplin.
