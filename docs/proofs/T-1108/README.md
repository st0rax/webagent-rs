**Referenz:** T-1108 — Test-Isolation: globale email_order serialisieren (Flaky account_slots-Test).

**Status:** `in_progress`; PR #269 open, nicht gemerged; `done` erst nach Merge (Closure in T-1089-Closure-PR #268).

**Commit:** `7babd5438b6048aa2df361449fd6f0f6b30cbc68` (T-1108-Commit; PR #269 open).

**Fund:** Windows Full Features CI (PR #268, run 50689177492, job 156412177421) panicte in `account_slots::tests::fill_missing_emails_from_order_labels_logged_in_slots` bei `crates/webagent-core/src/account_slots.rs:1187:9` mit `assert!(n >= 2, "junk clear + fill")`. Der Test schreibt die globale `data_dir()/accounts/email_order.json` und liest sie später; andere parallele Tests koennen die Datei zwischen beiden Schritten ersetzen. Der Linux-/aarch64-Lauf war grün, der Windows-Lauf nicht; das ist ein Test-Isolation-/Race-Problem, kein T-1089-Code-Fehler. Der T-1089-Kandidat selbst ist per PR #262 (`7636f53`) gemerged und CI-grün.

**Änderung:** `EMAIL_ORDER_LOCK` (process-local `Mutex<()>`) in `account_slots.rs`; `save_email_order`, `upsert_email_order`, `email_order_index` und `fill_missing_emails_from_order` serialisieren über gelockte Wrapper, mit privaten `*_unlocked`-Helpfern. Zusätzlich hat `config/paths.rs` einen test-only Thread-Override `with_test_data_dir` (mit `#[allow(dead_code)]` fuer den Lib-Target-Clippy); der Test laeuft in einem pro-Test-Datenordner und hält den Lock um `save_email_order_unlocked` + `fill_missing_emails_from_order_unlocked`. Damit kann kein anderer Test die Order-Datei interleaved ersetzen. Die Assertionen bleiben unverändert; der Test wird nicht geschwächt.

**Verifikation:** PR-#269-CI (Linux/Windows Full Features, aarch64, dependency audit) für den gesamten Suite-Lauf; JSON/diff/Startup-Simulation. Lokal kein `cargo`-Toolchain. Der Windows-Lauf aus PR #268 ist der Befund; der Re-Run von PR #269 nach T-1108 ist der Nachweis.

**Grenzen:** Test-Isolation only; kein Feature-/Release-/Deploy, kein WIP-Merge. T-1089 bleibt per PR #262 merged (done per #268); T-1108 ist in_progress.

**Nächste Aktion:** PR #269 reviewen/mergen; danach T-1089-Closure-PR #268 mit T-1108 mergen und Re-Run; danach T-1108 done/closed_via_pr 268.
