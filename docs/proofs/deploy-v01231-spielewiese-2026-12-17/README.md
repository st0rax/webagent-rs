**Referenz.** Deploy-Beleg der Feature-Welle `feat/relay-conversation-resume`; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# Deploy Spielewiese — v0.12.31 / Feature-Welle relay-conversation-resume (2026-12-17)

Kontrollierter Austausch der Produktiv-EXE in `C:\Users\lonov\Desktop\spielewiese`
**ausschliesslich aus dem GitHub-Release-Asset** des Tags `v0.12.31`.

## Bindung

- PR: #236 (`feat/relay-conversation-resume` → `master`)
- Merge-Commit: `815648c0a8fa5c10456aae3116f87b2801365cff`
  (Eltern: `a4c5d4aa130836ff17ed12c029a682378c0d682e` + gepruefter HEAD
  `e18623d5abc6c3d5b3fa776728156777e3fbaa7a`; Tree-Gleichheit zum geprueften
  HEAD im Merge-Schritt assertiert)
- Letzter Verhaltens-Commit: `e902fa3f82d65909e7f971802837140287ec84a2`
- Freigabe-Review: `APPROVED`, gebunden an den finalen HEAD `e18623d`,
  Reviewer-Konversation `https://chatgpt.com/c/6b239f1d-6cb0-83eb-8f78-1a5230149025`
  (Artefakt `feature-review-confirmation-20261217.json`, SHA-256
  `a7e8a63eef94de868afd66deef9ca22dff9bae3ac62df4e678a14e0058224558`)
- Release-Workflow `50138979940`: `success`

## Asset

| Datei | SHA-256 |
|---|---|
| `webagent-windows-x86_64.exe` | `82d0058a7649af6392de490bb5f1346b5c09503817b5299e377a7626764dfd0f` |
| `WebView2Loader.dll` | `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f` |

Vorheriger Stand: `d3d60bbc3173aecdbfd4febeeff712a21a089e6e4ff489cc1ef79d542b9b20e5`
(`webagent 0.12.30 (a4c5d4aa1)`).

## Erster Versuch: fehlgeschlagen und zurueckgerollt (2026-12-17 20:45)

Der erste Deploy endete mit `FAIL: 2 Pruefung(en) fehlgeschlagen.` und einem
automatischen Rollback (`state.json` zurueckgesetzt, alte EXE wiederhergestellt,
Bridge neu gestartet). Betroffene Doctor-Pruefungen:

1. `Auth: Token -> Modelle` — `doctor.ps1` kannte die Version `0.12.31` nicht.
   Die Versions-Tabelle ist bewusst **fail-closed** (unbekannte Version →
   `$expectedModelIds = $null`), damit der Doctor nicht gegen eine unbekannte
   Modellmenge gruen wird. Der Defekt lag damit im **lokalen Ops-Skript**, nicht
   im Binary.
2. `Watchdog-Aufgabe aktiv und kuerzlich gelaufen` — die Verifikation lief
   **im Wartungsfenster**. Der Doctor verlangt einen kuerzlich gelaufenen
   Watchdog mit Ergebnis 0; das Wartungsfenster pausiert den Watchdog
   absichtlich (`Wartung aktiv - Watchdog pausiert`), und der TaskScheduler
   meldet `LastRunTime`/`LastTaskResult` in diesem Fenster inkonsistent. Das
   TaskScheduler-Operational-Eventlog ist auf diesem Rechner deaktiviert
   (`enabled=False`), der historische Wert ist deshalb nicht nachtraeglich
   abfragbar; der Praezedenzfall T-1029 (02.12.2026) zeigt dieselbe Fehlerklasse.

Beide Ursachen lagen in den **Spielewiese-lokalen Ops-Skripten**
(`doctor.ps1`, `deploy-release.ps1`) — **kein Repo-Code** der Welle, kein
Defekt von v0.12.31.

## Behebung der Ops-Skripte (Spielewiese-lokal, mit Backup)

Backup vor dem Eingriff:
`ops-backup-20261217/doctor.ps1.bak` (SHA-256 `14b4b840a7ae6356…`) und
`ops-backup-20261217/deploy-release.ps1.bak` (SHA-256 `7f8102eb41eb79e2…`).

- `doctor.ps1`: Eintrag `0.12.31` in der Versions-Tabelle ergaenzt, mit
  **derselben** Modellmenge wie 0.12.30 (`auto` + 9 Brains inklusive `venice`).
  Begruendung: die Welle aendert ausschliesslich den Relay-/Resume-Pfad; die
  Brain-/Modell-Registry (`webagent_core::config::brains()` →
  `available_brains()`) ist vom Diff `a4c5d4aa..e18623d` **nicht** beruehrt.
  Die Pruefung vergleicht weiterhin die ID-Menge, nicht nur die Anzahl.
- `deploy-release.ps1`: das Wartungsfenster wird **vor** der Verifikation
  geschlossen (der Austausch ist abgeschlossen, der Watchdog soll den neuen
  Stand pruefen duerfen) und ein **frischer Watchdog-Lauf wird erzwungen und
  abgewartet** (`Wait-FreshWatchdogRun`); der Rollback oeffnet das
  Wartungsfenster vor dem Zurueckspielen der EXE wieder. Die Doctor-Pruefung
  selbst wird **nicht** aufgeweicht.

## Rehearsal gegen das identische Binary (vor der echten Welle)

Mit der **unveraenderten** Produktiv-EXE (0.12.30) wurde der komplette neue
Verifikationspfad geprueft: `DEPLOY_OK`, Doctor **24/24**, `state.json` und
EXE konsistent. Der Versionsstand blieb dabei unveraendert.

Beobachtung: der aufrufende Befehl wurde nach 20 Minuten durch ein Harness-
Timeout beendet, weil eine Pipe (`| Select-Object`) ihr Write-Handle an den
Enkelprozess (die Bridge) vererbt und dadurch nie EOF erreicht; der Timeout-
Abbruch nahm die Bridge mit. Der Watchdog hat die Bridge **selbstheilend**
wiederhergestellt (2026-12-17 22:21:15, PID 13988). Der echte Deploy wurde
deshalb **ohne Pipe** gefahren.

## Zweiter Versuch: erfolgreich (2026-12-17 22:36–22:40)

- `22:37:00` Wartungsflag vor der Verifikation entfernt, frischer Watchdog-Lauf
  abgewartet: `Watchdog frisch gelaufen: lastRun=2026-12-17 22:37:37 result=0`
- Doctor: **24/24 gruen**, `PASS: Setup konsistent.`
- `test-bridge`: **9/9 gruen** (health, modellkatalog, auth ohne/falscher Token,
  chat/completions, messages anthropic, responses, streaming SSE, opencode
  tool-loop), `PASS: Bridge vollstaendig gruen.`
- `DEPLOY_OK 82D0058A7649AF6392DE490BB5F1346B5C09503817B5299E377A7626764DFD0F`
- Verifikation des Wrappers: `exe_sha_changed`, `state_sha_matches_exe`,
  `state_version_matches_tag`, `loader_sha_matches_release_asset`,
  `bridge_health_ok` — alle `true`, `DEPLOY_VERIFIED`
- Launcher neu gestartet (PID 5288)

## Endzustand

| Groesse | Wert |
|---|---|
| `webagent.exe` | `82d0058a7649af6392de490bb5f1346b5c09503817b5299e377a7626764dfd0f` |
| `state.json` `binary_version` | `webagent 0.12.31 (815648c0a)` |
| `state.json` `binary_sha256` | `82d0058a7649af6392de490bb5f1346b5c09503817b5299e377a7626764dfd0f` |
| `WebView2Loader.dll` | `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f` |
| Bridge-Health | `{"service":"webagent-provider-bridge","status":"ok"}` |
| Prozesse | Bridge PID 4656 (`api serve --brain auto`), Launcher PID 5288 |
| Wartungsflag | nicht vorhanden |

Maschinenlesbarer Beleg: `deploy-spielewiese-v01231.json` (SHA-256
`70875709bce442e845333c49e493872575ef5a248c274e601adefe12b50ca1d3`), als
Release-Asset des Tags `v0.12.31` hochgeladen.

## Abgrenzung

- Der **eine** erlaubte Attempt-6-Continuation bleibt **fehlgeschlagen**
  (HTTP `502`, `Agent-Loop: max_rounds=12 erreicht ohne Textabschluss` am
  ersten Worker-Call). Fuer diesen Lauf wird **keine** „fertig“-Meldung
  erteilt; die Bereinigungs-Hoheit bleibt bei attempt-6.
- **B1** (stale Provider-Session-Pin) ist mit dieser Welle behoben, nach
  `master` integriert und hier deployed. **B2** (Local-only-Shell-Policy
  verweigert eine statische Kommandokette) bleibt **offen**.
- Ein weiterer Attempt-6-Lauf braucht die ausdrueckliche Freigabe des
  Eigentuemers.
