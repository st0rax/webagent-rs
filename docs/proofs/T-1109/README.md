# T-1109 — Current-state reconciliation and G-003 preflight manifest

> **Referenz.** Task proof and G-003 preflight manifest for T-1109. The live
> current state remains `docs/CURRENT_WORK.md`, `docs/CURRENT_WORK.json` and
> `docs/TASKBOARD.json`.

Stand: 2026-12-27. Dieses Dokument ist ein **Preflight**, kein G-003-Lauf.
G-003 bleibt offen; der volle Live-Autoresearch→Ship-Pipeline-Lauf wurde
nicht ausgeführt und es wird kein `live_review_ok` behauptet.

## Belegter Ausgangszustand

- `master` at the T-1109 content merge base: `163e5362d8afbac4f9fa5a1a44d2ec406f42bd4b` (PR-#282-Merge; vorher PR #285, PR #283 und PR-#280-Merge `336c767811adffb12f4dddc54f4fe098c8eb562c`; ursprünglicher Branch-Base-Stand `a142648407927fea519838e36a5d782e21750827`)
- `master` after PR #281: `a02e1e11fc90ce0d90af7cfae6c62043a0478ffc`
- Release: `v0.12.35`, Commit `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1`
- T-1062: `done`, Master-Merge `d2b97494770ef59647ef62b407a937aba8e57bc5`
- Doctor: 23/23; test-bridge: 9/9
- Taskboard at T-1109 start: 186 Tasks, 185 `done`, T-1109 `in_progress`, keine `free`-Zelle
- Taskboard after PR #281 merge: 186 Tasks, 186 `done`, T-1109 `done`, keine `free`-Zelle
- PR #280: Docs-Drift README/OVERVIEW, unabhängiges Review `REVIEW_OK`;
  per Eigentümerentscheidung trotz damals roter `build & test`-Jobs gemergt (`336c767`)
- PR #282: T-1110 Architektur-Ratchet, gemergt als `163e5362d8afbac4f9fa5a1a44d2ec406f42bd4b`
- PR #277: Android-WebView-PoC, nicht Teil dieses Preflights

## Arbeitsgegenstand des späteren Laufs

Ein kleiner, realer, reversibler Produkt- oder Dokumentationsauftrag mit
eigener Task-ID und DoD, der die Standard-Pipeline in
`crates/webagent-webui/src/launcher.rs` (`build_orchestrator_prompt`)
durchläuft. Local-only ist ausgeschlossen, weil es höchstens bei
`LOCAL_SDLC_ACCEPTED_INTEGRATION_PENDING` endet und G-003 nicht erfüllt.
Der konkrete Auftrag wird vor Laufbeginn im Manifest des Laufs gepinnt;
ein nachträglicher Wechsel des Arbeitsgegenstands macht den Lauf ungültig.

## Rollen

1. **Auftraggeber/Teamleiter:** pinnt Task-ID, DoD, Base-SHA, Brain, Host,
   Zeit-/Kostenbudget und Stop-Bedingungen; startet keine Stufe ohne Beleg.
2. **Coder:** setzt ausschließlich den gepinnten Scope um, liefert Diff und
   tatsächlich gelaufene Tests; kein Push und kein Merge in dieser Stufe.
3. **Unabhängiger Reviewer:** prüft Diff, Risiko und Tests ohne Coder-Kontext;
   `REVIEW_OK` nur mit ausreichendem Beleg, Findings gehen an den Coder.
4. **GitHub-Pfleger:** erst nach `REVIEW_OK` Branch, Push, PR nach `master`,
   Merge, passender Tag `v*` zu `Cargo.toml` und grüner Release-Workflow.
   Force-Push auf `master` zählt nicht.
5. **Dokumentator:** erst nach dem GitHub-Schritt `docs/CURRENT_WORK.md`,
   `docs/CURRENT_WORK.json`, Proofs und Taskboard auf gemessene Tag/SHA-Werte
   bringen.
6. **Kurzfassung:** was lief, was blockiert blieb, welche Belege existieren.

## Hosts und Voraussetzungen

- Windows-Spielewiese oder gleichwertiger Windows-Host mit deployter
  v0.12.35, funktionierender Teamleiter-/Worker-Konfiguration und
  eingeloggtem Brain. Zugangsdaten tippt nur der Eigentümer.
- GitHub-Schreibzugriff für Branch, PR, Merge, Tag und Release.
- Linux-Smoke-Host mit `libwebkit2gtk-4.1-0`, `ldd` ohne `not found`,
  `--version` und `oobe` am Release-Asset.
- Android/Termux-Smoke-Host für die aarch64-Binary: REPL und CLI starten;
  kein WebView und kein APK erforderlich.
- Release-Artefakte mit SHA-256: `webagent-windows-x86_64.exe` plus
  `WebView2Loader.dll` im selben Ordner, `webagent-linux-x86_64` und
  `webagent-aarch64-linux-android`.

## Proof-Pfade und Aufzeichnung

- Lauf-Manifest und Kurzfassung: `docs/proofs/G-003/<run-id>/README.md`
- Rohe Logs, Transkripte und Gate-Summaries: `docs/proofs/G-003/<run-id>/`
  mit Dateiname, Erzeugungszeit, Kommando, Exit-Code und SHA-256 je Artefakt.
- Jeder Gate-Lauf pinnt HEAD und Porcelain-Status vor und nach dem Lauf.
  Ein Gate mit null beobachteten Tests zählt als fehlgeschlagen.
- Capability-Belege nur über den bestehenden Proof-Gate mit TTL und
  Selektor-Hash; kein zweiter Beleg-Speicher.
- Secrets, Cookies, Profile und Tokens werden weder geloggt noch eingecheckt.

## Stop-Bedingungen

Der Lauf stoppt ohne „fertig“-Meldung, wenn eine dieser Bedingungen eintritt:

- Brain nicht eingeloggt, Sitzung abgelaufen oder Provider nicht verfügbar
- benötigter Host, GitHub-Schreibzugriff oder Release-Artefakt fehlt
- Coder-Diff verlässt den gepinnten Scope
- ein erforderliches Gate ist rot oder ohne beobachtete Tests
- Reviewer gibt kein `REVIEW_OK` oder Findings bleiben offen
- Ship-, Merge-, Tag-, Release- oder Deploy-Freigabe fehlt
- ein Worker scheitert terminal; keine stillen Wiederholungen ohne neue
  ausdrückliche Freigabe und neues Manifest

## Freigabegrenzen

T-1109 führt keinen Live-Provider-Lauf und keinen Attempt-6-Continuation-Lauf
aus und erstellt keinen Tag, kein Release und kein Deployment. Der eigentliche
G-003-Lauf sowie insbesondere Ship/Merge/Tag/Release/Deploy brauchen die
ausdrückliche Freigabe des Eigentümers.

## Merge

PR #281 head `aedd8477ee5323488a20248e5868fc63da79f221` was merged as
`a02e1e11fc90ce0d90af7cfae6c62043a0478ffc`. CI on that head was green for
Linux build and test, Windows full features, Linux WebView, aarch64 and
dependency audit. T-1109 is `done` after that merge. G-003 remains open.
No live run and no `live_review_ok` are claimed.
