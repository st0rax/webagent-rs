> **Referenz** — Merge-/Ship-Welle für T-1062 (Launcher-Agent Provider-Session-Kontext), 2026-12-21.

# T-1062 — Merge-Welle und lokale Gates

## Ergebnis

- Feature-Branch: `feat/autoresearch-orchestrator-gates`
- Vor dem Merge: `d8f599715e2733e28fec665dab7d529fbf57428b`
- Upstream: `origin/master` `d719b367698363a9f64fb8ce3ef485b06bdc7bf1` (PR #278)
- Integration: `git merge --no-ff origin/master`, kein Rebase
- Merge-Commit: `dbcda7c6b6539e4c359dee3063a74c9ed5e57975`
- Ergebnis: D-2/T-110x-Upstream und T-1062-Härtungen sind integriert; T-1062 ist nach dem Master-Merge `done` (Master-Merge `d2b9749`, Release `v0.12.35`/`aae4434`, Deploy `DEPLOY_OK C9F1863F9143…`). Details unten.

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
| `cargo test -p webagent-core --lib` | 756 passed before the 0.12.35 fix / 757 passed after it |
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

## Ship/Deploy v0.12.35 (2026-12-21)

- **0.12.34 nicht deployed:** Der volle Deploy lief bis `test-bridge`; `opencode tool-loop` war nach 198,1 s abgebrochen (Bridge-Timeout 180 s), Rollback auf `0.12.33`. Ein manueller Deploy mit `-SkipVerify` zeigte den echten Code-Defekt: direkte API-Prompts wurden mit dem Management-Cap von 8.000 Zeichen abgelehnt (Opencode-Prompt 25.939 Zeichen, `prompt_zu_lang`).
- **0.12.35-Fix:** Commit `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1`: neue `max_direct_prompt_chars_for` (nicht-Gemini 300.000, Gemini behält den Composer-Cap) im `relay_single_turn_checked`; der Managed-Loop kuerzt weiter über `max_prompt_chars_for`. Version `0.12.35`, Tag `v0.12.35`, Release-Run `50805765681` success; EXE-SHA-256 `C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`, Loader-SHA-256 `465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F`.
- **Deploy:** `deploy-release.ps1` aus dem Release-Asset, Backup `backups\deploy-20261221-165102`, Exchange 16:51:04, Verifikation bis 16:55:27. Doctor 23/23 OK (`PASS: Setup konsistent`), test-bridge 9/9 OK (`opencode tool-loop` 88,2 s; `PASS: Bridge vollstaendig gruen`), `DEPLOY_OK C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`. State: `binary_sha256` = C9F1863F9143..., `binary_version` = `webagent 0.12.35 (aae4434ef)`, Bridge health ok, PID unveraendert 35904.
- **Doctor-Anpassung:** Der lokale Doctor kannte die Modellmenge nur bis `0.12.34`; bei `0.12.35` blieb `expectedModelIds` null und der Auth-/Modellcheck schlug fail-closed fehl (automatischer Rollback). `doctor.ps1` ergaenzt `0.12.35` mit demselben 10-Modell-Satz; erneuter vollstaendiger Deploy grün.
- **Regressionsprobe:** Der vorher abgelehnte 25.939-Zeichen-Prompt lief mit `0.12.35` durch (`opencode run --auto --model webagent/chatgpt`, EXIT=0, `probe.txt` mit Marker `PROBE-798c929d` erstellt, Bridge-PID 35904 unveraendert).
- **Grenzen:** Der volle Live-Autoresearch→Ship-Pipeline-Lauf wurde nicht ausgeführt; nur `live-hub-review-ok.md` (Teilstrecke, 2026-12-12) und `session-context-smoke.md` (v0.12.28) liegen vor. Kein `live_review_ok` für die Pipeline. `0.12.34` ist nicht deployed und durch `0.12.35` ersetzt.

## Publish-Status

Erledigt: Master-Merge/Push `d2b9749`, Version `0.12.35`, Tag `v0.12.35` auf `aae4434`, GitHub-Release mit EXE/Loader (SHAs oben), Deploy aus dem Release-Asset nach `Desktop\spielewiese` mit `deploy-release.ps1` (`DEPLOY_OK C9F1863F9143...`), Doctor 23/23, test-bridge 9/9. Diese Datei und `CURRENT_WORK` sind aktualisiert. Der volle Live-Pipeline-Lauf wurde nicht ausgeführt (Grenzen).