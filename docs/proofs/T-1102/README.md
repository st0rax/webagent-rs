**Referenz:** T-1102 — T-1082 Greeting/Docs: `SessionEvent::Greeting` + `DOGFOODING.md`/`sdlc-dogfooding-goal.md`.

**Status:** `in_progress`; PR #272 open, nicht gemerged; `done` erst nach Merge (Closure-PR #273).

**Commit:** `76fcee8744d8562105974a49131521ec4f72ea1d` (T-1102 implementation commit; PR #272 open). **Final Head:** `ec0f30df0418f459da1d77169d39a3298f47a1ea` (reviewed content head; this proof update is metadata-only and does not change the reviewed content). Closure PR #273 records the merge commit.

**WIP-Basis:** `dee1c0d` (`refactor/T-1082-browser-surface-modules`). Gefilterter Content-Diff gegen `master` `f010920` für die T-1102-Dateien: 3 Dateien, 106 Zeilen neu, 2 gelöscht; der vollständige PR-Diff enthält zusätzlich die Board/Proof/CURRENT_WORK-Anpassungen (8 Dateien, 197/9). `crates/webagent-api/src/session/events.rs` (24/+-1) addiert `Greeting { text }` und einen Unit-Test; `docs/DOGFOODING.md` (1/1) aktualisiert die Brücken-Zeile; `sdlc-dogfooding-goal.md` (81 neu inkl. Referenz-Banner) ist der neue SDLC-Dogfooding-Plan für `teamleiter`.

**Review-Fix (Runde 1, REJECTED):** FINDING_1 (public enum source compatibility) und FINDING_6/7 (proof count) sind mit diesem Commit geschlossen: `SessionEvent` ist jetzt `#[non_exhaustive]`; vorhandene exhaustive Matches brauchen eine einmalige `_`-Arm-Anpassung, und der PR claimt keinen Null-Breaking-Change. Der Proof zählt `events.rs` korrigiert als 24/1 und nennt jetzt den reviewten Content-Final-Head `ec0f30df0418f459da1d77169d39a3298f47a1ea`; der Proof-Update ist metadaten-only und aendert den reviewed Content nicht. Der nächste Review liest diesen Commit und die korrigierte PR-Beschreibung in einer frischen Konversation; kein Merge vor `APPROVED`.

**Bewusst NICHT übernommen:** Der Rest des 86-Dateien-T-1082-WIP-Diffs (2.877 Insertionen / 12.202 Deletionen) — `provider_sessions.rs`, `shell_policy.rs`, `taskboard.rs`, `timeouts.rs`, Browser/WebView-Runtime, `web_ui.rs`/`web_ui_api.rs`, CLI/OPS, `src/main.rs`, `src/startup.rs`, die alten Docs/Proofs. Der T-1082-WIP-Branch `dee1c0d` bleibt unmergegt; T-1102 ist nur die kleine Greeting-/Docs-Spur. Kein `Cargo.toml`/Version/Platform-Change, kein Full-WIP-Merge.

**Verifikation:** PR-#272-CI (Linux/Windows Full Features, aarch64, dependency audit) für den gesamten Suite-Lauf; JSON/diff/Startup-Simulation. Lokal kein vollständiger Gate-Lauf; ein Relay-Binary wurde mit dem Toolchain-Cargo gebaut; GitHub CI ist der reale Gate-Lauf. Der neue Unit-Test `gruessung_ist_locker` war mit `event.text` auf dem Enum nicht kompilierbar; er matcht jetzt auf `SessionEvent::Greeting { text }` und prüft das Feld. `sdlc-dogfooding-goal.md` braucht per Startup-Test einen Referenz-Banner; dieser wurde oben gesetzt. Der Nachweis ist der CI-Lauf; die Änderungen sind klein und enthalten einen neuen Unit-Test.

**Grenzen:** T-1102 Greeting/Docs only; kein Full-T-1082-WIP-Merge, kein Cargo.toml-/Version-/Platform-Change, kein Android-/Chat-/B2-/Relay-/OPS-Umfang, kein Feature-/Release-/Deploy.

**Nächste Aktion:** PR #272 reviewen/mergen; danach T-1102 `done` per Closure-PR #273; T-1098 (Android-PoC), T-1099 (Chat-Skripte), T-1100+ (B2/Relay/Provider-Sessions/CLI/OPS) und T-1101 (Doku-Rest) als weitere Komponenten.
