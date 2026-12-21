## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- Live2: REVIEW_OK belegt (proof live-hub-review-ok.md); ABSENDE vor Ship
- Live3: Re-Review Findings (Taskboard) → Claude Composer-Timeout
- Live4: Crash 0xc0000409 (Locks); Live4b: mistral Kontingent + ChatGPT Composer 1/5817 → 502
- Lokal gruen: Framing, Escape/Dismiss, Transcript-Gate, Taskboard Branches/Mirror, account_slots
- Ship∥docs noch offen; mistral Kontingent bis ~21:00

## Naechste Aktion

Nach Mistral-Kontingent (~21:00) Live5 Review→ship∥docs; oder acct-6 Failover pruefen. Dann Commit/Push.

## Lokale Verifikation 2026-12-21 (OpenCode, uncommittet)

- `cargo test -p webagent-core --lib`: 686 passed; `webagent-transport`: 290 passed; `webagent-api`: 210 passed.
- `cargo clippy --all-targets -- -D warnings`, `cargo check --features tui`, `cargo check --no-default-features`: gruen.
- `cargo test --lib` (Root-Default mit WebView) blockiert hier durch fehlendes `dlltool.exe` der Werkbank, kein Codebefund; die drei Crate-Libs sind gruen.
- Zwei Test-Haertungen im selben Stand: `timeouts::test_env_multiplier` nutzt jetzt `resolve_from(..., None)` statt p95 aus Testmaschine; `account_slots`-Tests serilisieren die globale `email_order.json` (`EMAIL_ORDER_LOCK`).
- Kein Commit/Push/Tag/Release ohne Freigabe; Working Tree bleibt absichtlich unsauber.

## Dogfooding-Lauf 2026-12-12 22:48 (Projektleitung Mistral/OpenCode)

- goal: Desktop\Spielewiese\goal.md; Auftrag: sdlc-dogfooding-goal.md (Repo-Root)
- Rollen designer + acceptance_agent neu angelegt (data/agents/*.json); unnamed `_.json` nur dokumentiert, nicht angefasst
- Launcher neu gestartet mit cwd=C:\Users\lonov\webagent-rs (PID 74404, Port 53871); alter Launcher (Spielewiese-cwd) hatte falschen Workspace-Root
- Stale SingletonLocks bereinigt nach WebView-Freeze (502 Navigation timeout claude.ai/new)
- Dogfooding-Turn an teamleiter gesendet 22:49:40 (curl PID 47484, max 3600s) — Launcher 74404 starb, Turn verloren; watchdog-Launcher 50808 startet mit falschem cwd (Spielewiese)
- v2 23:23: Launcher manuell mit cwd=Repo neu gestartet (PID 19964, Port 65070) — aber webagent.exe abgestuert (Windows-Dialog "funktioniert nicht mehr", Port Zeitlimit), Prozess 19964 beendet
- v3 00:42: Launcher neu gestartet (PID 13692, Port 57311, cwd=Repo korrekt), Auftrag erneut gesendet (curl 63976, max 3600s) — laeuft
