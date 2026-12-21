**Referenz:** T-1096 — T-1089-WIP-Triage: gemischten Snapshot in Tasks/Branches zerlegen.

**Status:** `done` auf `master` via PR #261 (Merge-Commit `1df046968661802d0a604de80fa8b39e154fa6bd`); PR #262 schließt nur den T-1096-Status.

**Commit:** `60a1c3e` (T-1096-Commit); PR #261 merged as `1df0469`; PR #262 closes T-1096.

**WIP-Basis:** `0314fa4` (`refactor/T-1089-test-organisation`, Snapshot, **nicht für master**). Diff gegen `master`: 98 Dateien, ca. 12.524 Zeilen neuen Code, 2.569 Gelöschte. Der WIP ist eine Sammelstellung, kein einziges Feature.

**Komponenten-Map:**

| # | Komponente | WIP-Kommt / Commits | Kerndateien | Vorschlag Task/Branch | Status |
|---|---|---|---|---|---|
| 1 | T-1089 Test-Organisation | `48f4a67` | `tests/api/api_bridge.rs`, `tests/controller/controller.rs`, `tests/webui/web_ui.rs`, `tests/webui/web_ui_api.rs`, `#[path]`-Anpassungen, `.github/workflows/ci.yml`, `events.rs`-Fix, Proof | T-1089 / `triage/T-1089-test` | **Kandidat ready** (`a965357`, auf `79f5cce` gepickt; Docs-Konflikte mit current master resolved) |
| 2 | Doctor-Modultrennung | `9ab017c` + `5a2a00c` + `59c66d0` + `79449bb` | `crates/webagent-core/src/doctor.rs` -> `doctor/{mod,check,infer,locks,recovery,run_all,runs,tests}.rs` | T-1097 / `refactor/T-1097-doctor-module` | Kandidat; **nicht** `9ab017c:Cargo.toml` übernehmen (alt 0.12.30/platform defaults) |
| 3 | Android-PoC | `9ab017c` | `crates/webagent-android-poc/**`, `.github/workflows/android-build.yml` | T-1098 / `feature/T-1098-android-poc` | Kandidat; große Binaries/Cargo.lock bewusst prüfen |
| 4 | Agent-Chat-Skripte | `9ab017c` | `scripts/agent_chat/**`, `scripts/agent_chat_v1_backup/**`, `chat_server_v2.md`; `net_scan.py` separat prüfen | T-1099 / `chore/T-1099-agent-chat-scripts` | Kandidat; self-contained |
| 5 | B2/Relay/Provider-Sessions/CLI-OPS | `0314fa4`/WIP-Anzatz | `crates/webagent-core/{provider_sessions,shell_policy,brain,lib,taskboard}.rs`, `crates/webagent-api/src/relay.rs`, `agent_tools.rs`, `crates/webagent-transport/...`, `crates/webagent-tui/src/chat_agent.rs`, `src/cli/{ask_run_relay,mod}.rs`, `src/commands/ops.rs`, `src/main.rs` | T-1100+ / mehrere Tasks (B2, Relay, Provider-Sessions, CLI/OPS) | **Nicht ein Task**; erst nach Unterteilung |
| 6 | T-1082 Greeting/Docs | `refactor/T-1082-browser-surface-modules` @ `dee1c0d` | `crates/webagent-api/src/session/events.rs` (+Greeting), `docs/DOGFOODING.md`, `sdlc-dogfooding-goal.md` | T-1102 / `refactor/T-1102-t1082-greeting-docs` | Kleiner Kandidat; Docs ggf. aktualisieren |
| 7 | Root-/Doku-Rest | `9ab017c`/`0314fa4` | `AGENTS.md`, `CONTRIBUTING.md`, `GOALS.md`, `README.md`, `START_HERE.md`, `PI_AGENT_COMMUNICATION*.md`, `REVIEW-CHATGPT-HOWTO.md`, `goal_aider.md`, `sdlc-dogfooding-goal-linux.md`, `webagent_linux_dev.md`, `webagent-rs-xcomp.txt` | T-1101 / `docs/T-1101-wip-docs-cleanup` | Veraltet/historisch; nicht als Ganzes mergen |

**Regeln:**
- Kein WIP-Merge; jede Komponente ein Task/ein Branch/ein Scope.
- Kein `cargo` lokal (kein Toolchain); CI läuft über PR.
- Der T-1089-Test-Kandidat ist der erste, der reviewbar ist; die übrigen erst nach Map-Freigabe/Unterteilung.
- Backups/`/root/webagent-rs-sdlc` bleiben unangetastet.

**Abschluss:** PR #261 merged as `1df0469`; PR #262 schließt T-1096 `done`. Nächste Aktion: PR #262 (T-1089-Kandidat) reviewen/mergen; danach T-1089 `done` und die nächste Komponente starten.
