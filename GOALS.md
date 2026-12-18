# GOALS — Wegweiser

**Für jeden Contributor, bis auf weiteres:** Das fertige Produkt ist **G-003**.
Geschlossene Ziele darunter sind Historie, kein Ersatz für diese Definition.
Operativer Stand bleibt `docs/CURRENT_WORK.md`. Task-Claims bleiben `docs/TASKBOARD.json`.
Ein grüner Build, ein Release-Download oder ein leeres Board ist nicht das fertige Produkt.

## G-001 ✅ ABGESCHLOSSEN (12.09.2026, v0.11.3)
> Fertig: Webagent-Rust zu funktionierendem Bazaar-Projekt. Beleg: `docs/proofs/G-001/g001-abschluss-2026-09-12.json`.

## G-002 ✅ ABGESCHLOSSEN (25.11.2026, eng begrenzt)
> Ziel: T-961 live evidence — chatgpt ruft nach einem erfolgreichen Werkzeugaufruf in derselben Sitzung weiter Werkzeuge auf, belegt durch rohe Pi-Transkripte.
>
> Der Eigentümer hat am 2026-11-25 die autonome Fortführung bis zur Endabnahme freigegeben. Unter `docs/proofs/T-961/semantic-denial-retry/` liegen zwei kausale Live-Läufe: Die semantische Werkzeugverweigerung wurde ausgelöst, der einmalige Frisch-Chat-Retry griff, und beide Läufe endeten mit 5/5 echten Werkzeugturns und strict PASS. 14 strict-clean Läufe insgesamt. T-961 ist `done`. Die ursprünglich ebenfalls geforderte Kontozustands-Notiz wurde **nicht** nachgeliefert und keine Kontoeinstellung geändert; die Ursache des Modellverhaltens bleibt nicht isoliert. Andere Fehlerklassen (vorzeitiger Textabschluss, UI-Sendefehler) sind nicht adressiert. Merge, Tag, Release und Deployment sind **nicht** Teil der Abnahme.

## Offene Gates / Produktbogen (Stand 2026-12-12)

- ~~**T-961 / G-002**~~ erledigt (enge Retry-Abnahme; Kontozustandsprüfung bewusst ausgelassen).
- ~~**Terminal-Chat #116**~~ Slices 1–3 (T-1024..T-1026): Viewport, Continuity, Streaming/Cancel, Tool-Status-Leiste. Deferred optional: AgentController-/Bridge-Tool-Events in `webagent chat`, Token-Metriken nur mit echten Backend-Werten, chat/repl/tui vereinheitlichen.
- ~~**T-1027..T-1030 CLI-Cleanup**~~ erledigt (PRs #125–#128).
- ~~**Phase 18 Struktur-Bazaar (T-1031..T-1037)**~~ erledigt (Send/Verify/CLI-Dual-Surface/Diagnose-JSON/tui-benchmark).
- ~~**Phase 19 Struktur-Bazaar (T-1038..T-1045)**~~ erledigt (God-File-Module + Root-Crate-/CLI-run-Design).
- ~~**Phase 20 Root-Crate Extraktion (T-1046..T-1049)**~~ erledigt (Fassade, `webagent-benchmark`, `webagent-controller`).
- ~~**Phase 21 UI-Crate Extraktion (T-1050..T-1052)**~~ erledigt (PRs #163/#165/#167; Anweisung bleibt in `docs/arch/STRUCTURE_BAZAAR.md`). F-jobs bleibt off-board.
- ~~**Phase 22 Follow-ups (T-1053..T-1057)**~~ erledigt (Board: alle `done`, Stand 2026-12-08+).
- **PR #69** geschlossen ohne Merge — Pi-Rerun/curl-SDK-Live-Punkte bleiben unbewiesen (nicht Blocker für diesen Bogen).

## G-003 OFFEN — bis auf weiteres das fertige Produkt

> Nicht abgeschlossen. Ein Compile, ein Release-Download oder ein Android-PoC ist nicht lauffähig. Lauffähig ist ein belegter SDLC-Lauf von webagent selbst. Ältere Dogfood-Versuche, einschließlich Attempt 6, zählen nicht: `docs/CURRENT_WORK.md` führt sie als nicht fertig.
>
> Es gibt keine Datei `sdlc.md`. Das war die persönliche Definition des Eigentümers: der Supervisor (OpenCode oder Pi) führt das Dogfooding und entwickelt und debuggt webagent-rs, bis ein SDLC-Lauf sauber durchläuft. Diese Definition ersetzt keine Belegstufe unten und ist kein zweites Pflichtenheft.

Der Lauf folgt der Standard-Pipeline in `crates/webagent-webui/src/launcher.rs` (`build_orchestrator_prompt`), nicht dem Local-only-Modus. Local-only endet höchstens bei `LOCAL_SDLC_ACCEPTED_INTEGRATION_PENDING` und erfüllt G-003 nicht.

Stufen, in dieser Reihenfolge, jede mit Beleg. Ohne Beleg ist die Stufe nicht passiert:

1. Auftrag mit Task-ID und DoD. Autoresearch nur, wenn der Lauf die Standard-Pipeline ohne Local-only fährt.
2. Coder: Umsetzung im Repo, Diff und tatsächlich gelaufene Tests. Kein Push und kein Merge in dieser Stufe.
3. Reviewer: unabhängige Prüfung von Diff, Risiko und Tests. `REVIEW_OK` nur mit ausreichendem Beleg. Findings gehen zurück an den Coder. Ohne `REVIEW_OK` kein Ship.
4. GitHub-Pfleger erst nach `REVIEW_OK`: Branch, Push, PR nach `master` gemergt, Tag `v*` passend zu `Cargo.toml`, Release-Workflow grün. Force-Push auf `master` zählt nicht.
5. Dokumentator erst nach dem GitHub-Schritt: `docs/CURRENT_WORK.md`, `docs/CURRENT_WORK.json`, Proofs und Taskboard so, dass Text und gemessener Tag/SHA übereinstimmen.
6. Kurzfassung: was lief, was blockiert blieb.

Ship-Beleg von Stufe 4 sind die drei README-Artefakte, nicht nur die Windows-EXE, die der Orchestrator-Text heute nennt. Die engere Vorlage in `launcher.rs` ersetzt diese Tabelle nicht:

- `webagent-windows-x86_64.exe` und `WebView2Loader.dll` im selben Ordner, mit SHA
- `webagent-linux-x86_64` mit SHA
- `webagent-aarch64-linux-android` mit SHA

Plattform-Rauch am Release-Asset, nicht am PoC und nicht am Coder-Laptop:

- Windows: EXE und DLL zusammen, `webagent --version`, `oobe`. WebView2 ist die eingebettete Brain-Fläche.
- Linux: `libwebkit2gtk-4.1-0` vorhanden, `ldd` ohne `not found`, `--version`, `oobe`. Login nur mit grafischer Session. Ein grüner CI-Build allein reicht nicht.
- Android/Termux: die aarch64-Binary startet REPL und CLI. Kein WebView und kein APK. Ein fehlendes Fenster ist dort kein Fehlschlag.

Nicht G-003: Alpine- oder proot-Compile, `cargo-ndk`, `crates/webagent-android-poc`, musl-Binary statt `webagent-linux-x86_64`, Fernbetrieb (weiter No-Go). Der Build-Host ist nicht vorgeschrieben; der Lauf ist es. Kreuzwege stehen in `webagent-rs-xcomp.txt`.

Einstieg für einen neuen Contributor ohne Chat: die erste `free`-Zelle in `docs/TASKBOARD.json` (zuerst T-1063). Ein Board ohne `free` schließt G-003 nicht; dann gilt die Standing-Regel in der README, nicht eine Rückfrage an den Maintainer.

## Was wahr ist (Hygiene 2026-12-12)

- **Spielewiese / Release:** operative Wahrheit nur in `docs/CURRENT_WORK.md` (aktuell v0.12.12-Linie); SHA/Commit dort nachmessen, nicht hier einfrieren.
- **Board:** `docs/TASKBOARD.json` hat keine offenen Tasks (`as_of` kann hinterherhinken; Statuszellen zählen).
- **Tag-Drift:** historisch Cargo `0.11.10` vs Tag `v0.11.12` — mit `0.12.0` beendet; ältere Tags bleiben Geschichte. Patch-Lücke `v0.12.11` (Sprung 0.12.10→0.12.12) ist bewusst/historisch, kein fehlendes Asset.
- **Default-Brain:** CLI/`api serve` Default bleibt `chatgpt`; Ops/Spielewiese nutzt bewusst `--brain auto` (`ensure-bridge.ps1`).
- **Grenzen:** Fernbetrieb/Monitoring No-Go; DeepSeek nur manuell.

Status: **FINISH-Bogen und Struktur-Bazaar Phase 18–22 auf dem Board geschlossen**. Das schließt G-003 nicht. Bis auf weiteres definiert G-003 das fertige Produkt, und dieser Lauf ist offen. Produktarbeit läuft über Releases/`CURRENT_WORK` (Launcher-Linie), nicht über freie Phase-21-Claims. Fernbetrieb weiter No-Go (`docs/PRODUCTION_READINESS.md`). Operative Wahrheit: `docs/CURRENT_WORK.md` + `docs/TASKBOARD.json`.
