# Beleg T-1090 — Repo-Ordnung: WIP isolieren, sauberen Start und Board-/Doku-Konsistenz
**Referenz:** Beleg/Arbeitsdokument für T-1090; kein Archiv.

**Status:** implementiert auf `chore/T-1090-repo-order`; PR #254 offen, noch nicht gemerged — per Repo-Regel nicht `done`.
**Owner:** `local/opencode`
**Branch:** `chore/T-1090-repo-order`
**Base:** `origin/master` `50b19ad20b82c6c65d442151ce6c4d3951a317e`
**T-1090-Commit:** `4d1c7d7cc3515b2162b5cb5a31c5e718c1d5b35f` (erster T-1090-Commit; Folge-Doku-Commits pinnen diesen SHA).
**Pull-Request:** #254 — https://github.com/st0rax/webagent-rs/pull/254 (open, docs-only).
**Bundel:** Diese Inhalte sind in T-1092/PR #256 gebündelt; #254 wird als superseded geschlossen.

## Ausgangslage

- `/root/webagent-rs` war auf `refactor/T-1089-test-organisation` (`79449bb`) mit einem **laufenden Merge** von `origin/master` (`MERGE_HEAD 5360f5a`) und einem stark gemischten, teils gestageten, teils unstaged Working Tree.
- Der gemischte Inhalt enthielt u. a.: die T-1089-Testverschiebung, den `events.rs`-Fix, den Doctor-Modultrennungssnapshot, einen Android-PoC, Chat-Server-Skripte, B2/Relay/Provider-Session-Änderungen sowie viele Doku-/Belegdateien. Das war kein kohärentes T-1089-Slice.
- `docs/TASKBOARD.json` im Master stand auf `as_of 2026-12-12` und wies T-1062 als `in_progress` aus; T-1063..T-1065 und T-1089 fehlten dort. Der WIP-Snapshot hatte sie teils auf `done`/`claimed` gesetzt.
- Der Master-README hatte keinen Abschnitt „Sent here to contribute?“, obwohl `START_HERE.md` auf genau diesen Abschnitt verweist.

## Getan

1. **WIP ohne Verlust gesichert:** Der laufende Merge wurde als Merge-Commit `0314fa4` auf `refactor/T-1089-test-organisation` abgeschlossen. Ein zusätzlicher Snapshot-Branch `chore/T-1089-wip-ordnung-20261219` zeigte auf `0314fa4` und wurde nach `origin` gepusht. Der T-1089-Worktree ist danach clean. Der Snapshot ist **kein Merge-Entwurf** und nicht für `master` bestimmt.
2. **Frischer Start:** Neues Worktree `/root/webagent-rs-clean` auf `origin/master` `50b19ad`, Branch `chore/T-1090-repo-order`. Der alte, gemischte T-1089-Baum bleibt erhalten, wird aber nicht weiterbearbeitet.
3. **Board reconciliert:** `docs/TASKBOARD.json` und `-md` wurden auf den tatsächlichen Stand gebracht:
   - T-1062 bleibt **`in_progress`** (der WIP hatte es auf `done` gesetzt; das wurde **nicht** übernommen, weil die DoD „volle Team-Pipeline“ nicht erfüllt ist und der Host-Blocker offen bleibt).
   - T-1063, T-1064, T-1065 sind **`done`** (Doku-Belege/PRs wie im WIP dokumentiert).
   - T-1089 bleibt **`claimed`** (`local/opencode`, `refactor/T-1089-test-organisation`; WIP-Snapshot `chore/T-1089-wip-ordnung-20261219`).
   - T-1090 ist **`in_progress`** (implementiert, PR #254 offen, nicht gemerged; `done` erst nach Merge in `master`).
4. **README repariert:** Der Master-README erhielt den fehlenden Abschnitt „Sent here to contribute?“ in der aktuellen Fassung. Die frühere stale-Zellen-Liste T-1063..T-1065 als „frei“ wurde **nicht** übernommen; stattdessen steht der Board-Verweis plus der Standing-Rule.
5. **Übergabe aktualisiert:** `docs/CURRENT_WORK.md` und `docs/CURRENT_WORK.json` enthalten einen neuen T-1090-Abschnitt mit Snapshot-Branch, sauberem Start, Board-Stand und Grenzen. Die D-2-Informationen bleiben erhalten und sind nicht überlagert.
6. **Merge offen:** T-1090 bleibt `in_progress`, bis PR #254 reviewt und in `master` gemerged ist. Der Snapshot-Branch und der T-1089-WIP bleiben unverändert erhalten.

## Verifikation (tatsächlich gelaufen)

- `python3 -m json.tool docs/TASKBOARD.json` → Exit `0`, gültiges JSON.
- `python3 -m json.tool docs/CURRENT_WORK.json` → Exit `0`, gültiges JSON.
- `git diff --check` → sauber, keine Whitespace-Fehler.
- `git status --short --branch` → nach dem Commit clean auf `chore/T-1090-repo-order`.
- **Keine Rust-Gates gelaufen:** Die Umgebung ist Alpine Linux ohne `rustc`/`cargo` in `PATH`; es wurden daher keine `cargo test`/`clippy`/`fmt`-Befehle ausgeführt oder als grün gemeldet. Diese Welle hat keine Code-Änderung.

## Grenzen

- Kein Merge des WIP in `master` oder `refactor/T-1089-test-organisation`.
- Keine Löschung von Branches, Worktrees oder Dateien; der WIP ist nur gesichert, nicht bereinigt.
- Kein Release, kein Tag, kein Deploy, keine Live-Provider-Tests.
- Die T-1089-WIP-Inhalte (Android-PoC, Doctor-Modultrennung, Chat-Server, B2/Relay/Provider-Sessions, Testverschiebung) sind **noch nicht triagierte** Einzelständchen. Sie brauchen künftig eigene Tasks/Branches, bevor etwas davon gemerged wird.
- Der nächste Produkt-Schritt bleibt die D-2-Welle/Re-Review wie in `docs/CURRENT_WORK.md` beschrieben; diese Ordnungs-Welle ändert daran nichts.
