> **Referenz** — Merge-/Ship-Welle für T-1062 (Launcher-Agent Provider-Session-Kontext), 2026-12-21.

# T-1062 — Merge-Welle und lokale Gates

## Ergebnis

- Feature-Branch: `feat/autoresearch-orchestrator-gates`
- Vor dem Merge: `d8f599715e2733e28fec665dab7d529fbf57428b`
- Upstream: `origin/master` `d719b367698363a9f64fb8ce3ef485b06bdc7bf1` (PR #278)
- Integration: `git merge --no-ff origin/master`, kein Rebase
- Merge-Commit: dieser Commit (SHA wird nach dem Commit im Working Tree/`CURRENT_WORK` festgehalten)
- Ergebnis: D-2/T-110x-Upstream und T-1062-Härtungen sind integriert; T-1062 ist bis zum Master-Merge `in_progress`.

## Semantische Konfliktauflösung

| Datei | Auflösung |
|---|---|
| `crates/webagent-api/src/agent_tools.rs` | Upstream-`ManagedTurnRequest`, `run_managed_tool_turn_with_request_and_relay`, `relay_turn` behalten; T-1062 `require_tools`, `safe_limit`, Transcript-Review-Gate und Budget-Framing integriert |
| `crates/webagent-api/src/relay.rs` | Upstream-`resolve_post_send_conversation` verwendet; doppelte Pin-Umbiege-Logik entfernt |
| `crates/webagent-core/src/account_slots.rs` | `EMAIL_ORDER_LOCK` und `with_test_data_dir`-Isolierung behalten |
| `crates/webagent-core/src/taskboard.rs` | Branch-Prefix-Test inkl. `feat` behalten; aktive Claims prüfen nur `claimed` |
| `crates/webagent-core/src/tool_runner.rs` | `.git`-Guard, `note_file_tool_denial` und Multi-Root-Helfer (`read_text_in_roots`, `apply_write_in_roots`, `apply_edit_in_roots`) integriert |
| `crates/webagent-transport/src/browser/backend.rs` | T-1062 `canonical_conversation_url`/Stabilitätscheck plus D-2 `gated_navigation`; `PageDriver`-Import ergänzt |
| `crates/webagent-transport/src/webview_runtime/runtime.rs` | Begrenztes Join behalten; Upstream-TOCTOU-Helfer `clear_stale_webview_locks_with` plus öffentlicher Wrapper; Doppel-Implementierung entfernt |
| `crates/webagent-webui/src/launcher.rs` | Upstream-`handle_message_agent_call`, Worker-Budget/Caps und `WorkerTurnResult`; T-1062-Review-Gate, Transcript-Scan, Dispatch-Cap und Prompt-Text integriert |

## Compile-/Testfixes

- Fehlender `crate::page_driver::PageDriver`-Import unter `feature = "webview"` ergänzt.
- Doppelte `clear_stale_webview_locks`-Funktion aufgelöst; der TOCTOU-Helfer aus dem Upstream bleibt, der öffentliche Wrapper ruft ihn mit `profile_in_use`.
- `cargo fmt --all` über die Merge-/Formatierungsfläche angewendet.
- Staler API-Test ersetzt: `non_gemini_prompt_is_not_changed` → `non_gemini_prompt_is_clipped_at_budget`. Der alte Test erwartete für ChatGPT 100k Inhalt keine Kürze; die Produktionslogik kappt ChatGPT bei 8.000 Zeichen. Neuer Test prüft Kürze, Marker und exakte Grenze. Produktionsverhalten unverändert.

## Gates (2026-12-21, lokal)

| Gate | Ergebnis |
|---|---|
| `cargo test -p webagent-core --lib` | 756 passed, 0 failed |
| `cargo test -p webagent-transport --lib` | 308 passed, 0 failed |
| `cargo test -p webagent-api --lib` | 233 passed, 0 failed |
| `cargo clippy --all-targets -- -D warnings` | grün |
| `cargo check --features tui` | grün |
| `cargo check --no-default-features` | grün |
| `cargo fmt --all -- --check` | grün |
| `git diff --check` | grün |
| Root-`cargo test --lib` | blockiert durch fehlendes `dlltool.exe` in dieser Werkbank; kein Codebefund, Crate-Libs grün |

Die Crate-Libs sind der relevante Build für die drei beteiligten Crates. Der Root-Default-Test braucht WebView2/Linker-Werkzeuge, die in dieser Werkbank fehlen.

## Lebendbeleg / Grenzen

- `docs/proofs/T-1062/live-hub-review-ok.md` deckt nur die Teilstrecke ab (Autoresearch→Coder, Reviewer-`REVIEW_OK`, anschließender Sende-Abbruch).
- Der volle Autoresearch→Coder→Reviewer→GitHub+Doku-Pipeline-Lauf wurde für diesen Merge nicht ausgeführt. Es wird kein `live_review_ok` für die Merge-Welle behauptet.
- Kein Full-Live-Smoke, kein Produktiv-Deploy in diesem Dokument; die Ship-Fakten folgen nach Master-Merge, Tag/Release und Deploy aus dem Release-Asset.

## Publish-Status

Noch offen: Master-Merge/Push, Version `0.12.34`, Tag `v0.12.34`, GitHub-Release mit `webagent-windows-x86_64.exe` + `WebView2Loader.dll`, Deploy aus dem Release-Asset nach `Desktop\spielewiese` mit `deploy-release.ps1`, danach Aktualisierung dieser Datei und `CURRENT_WORK`.