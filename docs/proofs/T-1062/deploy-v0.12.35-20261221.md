> **Referenz:** Deploy-/Release-Beleg für T-1062 (Launcher-Agent Provider-Session-Kontext), 2026-12-21. Produktivstand: `0.12.35`.

# T-1062 — Release v0.12.35 und Deploy nach Spielewiese

## Ergebnis

T-1062 ist **`done`**: Master-Merge `d2b97494770ef59647ef62b407a937aba8e57bc5`, Release `v0.12.35` auf `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1`, Deploy aus dem GitHub-Release-Asset mit `DEPLOY_OK C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`. Der Produktivstand ist `0.12.35 (aae4434ef)`, Bridge health ok, Doctor 23/23, `test-bridge` 9/9 inkl. `opencode tool-loop` (88,2 s).

Der Release `0.12.34` existiert, wurde aber **nicht** produktiv deployed: er hatte einen echten Code-Defekt bei direkten API-Prompts (Management-Cap 8.000 statt 300.000 Zeichen) und einen Testbridge-Timeout im `opencode tool-loop` (198,1 s vs. 180 s). `0.12.35` behebt den Prompt-Fall und ist der deployte Stand.

## Release-Fakten

| Feld | Wert |
|---|---|
| Version | `0.12.35` |
| Tag | `v0.12.35` |
| Tag/Release-Commit | `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1` |
| Release-Workflow | Run `50805765681`, Conclusion `success` (nach Re-Run; der erste Attempt scheiterte transient an einem `apt-get`-Timeout in der Verify-Job, Exit 124, ohne Testbefund) |
| Release-URL | https://github.com/st0rax/webagent-rs/releases/tag/v0.12.35 |
| EXE | `webagent-windows-x86_64.exe`, SHA-256 `C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3` |
| Loader | `WebView2Loader.dll`, SHA-256 `465A7DDFB3A0DA4C3965DAF2AD6AC7548513F42329B58AEBC337311C10EA0A6F` |
| EXE-Version | `webagent 0.12.35 (aae4434ef)` |

Der Release-Run grün nach dem Re-Run hatte alle Jobs: `verify tag, manifest, tests`, `linux-x86_64`, `android-aarch64`, `windows-x86_64` und `github-release`.

## Code-Fix (0.12.34 → 0.12.35)

Commit `aae4434effb2e34b0d1d8b49a96bc94cb23e52a1` — `fix(api): keep direct API prompts out of managed prompt budget`.

- `crates/webagent-core/src/config/limits.rs`: neue Funktion `max_direct_prompt_chars_for(brain_id)` — nicht-Gemini `300_000`, Gemini behält den Composer-Cap via `max_prompt_chars_for`.
- `crates/webagent-api/src/relay.rs`: `relay_single_turn_checked` nutzt jetzt `max_direct_prompt_chars_for` statt des Management-Caps. Der Managed-Loop kuerzt weiter separat über `frame_within_budget`/`safe_limit` mit `max_prompt_chars_for`.
- `crates/webagent-core/src/config/mod.rs`: Re-Export der neuen Funktion.
- `Cargo.toml`/`Cargo.lock`: Version `0.12.35`.
- Test: `direct_prompt_limit_ist_fuer_nicht_gemini_gross` prüft 300.000 für ChatGPT und dass der Wert > 25.939 ist; Gemini bleibt auf den Composer-Cap.

Lokale Gates nach dem Fix (vor dem Deploy): `webagent-core` **757 passed**, `webagent-api` **233 passed**, `webagent-transport` **308 passed**, Clippy `-D warnings` grün, `check --features tui` grün, `check --no-default-features` grün, `fmt --check` grün. Root-`cargo test --lib` war in dieser Werkbank durch fehlendes `dlltool.exe` blockiert (kein Codebefund).

## Deploy-Fakten

- Skript: `C:\Users\lonov\Desktop\spielewiese\deploy-release.ps1`
- Quelle: ausschließlich das GitHub-Release-Asset `webagent-windows-x86_64.exe` (nicht lokales Build-Artefakt).
- Backup: `C:\Users\lonov\Desktop\spielewiese\backups\deploy-20261221-165102`
- Exchange: 2026-12-21 16:51:04 (alt `889B51659F0E…`, neu `C9F1863F9143…`)
- Verifikation: 16:51:59–16:55:27
- Ergebnis: `DEPLOY_OK C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`
- `state.json`: `binary_sha256` = `C9F1863F9143CB8F05601BB8813F68D143861FF2988554A06342BA2C748879D3`, `binary_version` = `webagent 0.12.35 (aae4434ef)`
- Bridge: `http://127.0.0.1:8788`, health ok; Bridge-PID vor/nach der Regressionsprobe unverändert `35904`.
- Doctor: 23/23 `[OK]`, `PASS: Setup konsistent`.
- `test-bridge`: 9/9 `[OK]` — health, Modellkatalog, Auth (ohne/falscher Token), chat/completions, messages (Anthropic), responses, streaming (SSE), `opencode tool-loop` (88,2 s); `PASS: Bridge vollstaendig gruen`.

### Regressionsprobe (25.939 Zeichen)

Der bei `0.12.34` abgelehnte direkte API-Prompt (Opencode, `webagent/chatgpt`) wurde erneut gestartet:

- Befehl: `opencode run --auto --model webagent/chatgpt "Erzeuge die Datei probe.txt mit genau folgendem Inhalt: PROBE-798c929d"`
- Ergebnis: `EXIT=0`, `probe.txt` existiert, Inhalt enthält den Marker `PROBE-798c929d`, Bridge-PID `35904` unverändert, health ok.
- Das belegt den Fix: der direkte API-Pfad akzeptiert den 25.939-Zeichen-Prompt; der Managed-Loop kürzt weiterhin korrekt.

## Fehlende Versuche / Rollbacks (dokumentiert, nicht verschwiegen)

1. **0.12.34 voller Deploy (13:06–13:12):** Doctor 23/23 grün, aber `test-bridge` fiel bei `opencode tool-loop` nach 198,1 s ab (Bridge-Timeout 180 s). Automatischer Rollback auf `0.12.33`. Ursache war der Bridge-Timeout, nicht der Prompt-Fix; später auf 600 s korrigiert.
2. **0.12.34 manueller Deploy mit `-SkipVerify` (13:37):** Der Austausch selbst war grün, die manuelle Prompt-Probe zeigte aber `prompt_zu_lang: chatgpt nimmt maximal 8000 Zeichen, erhalten 25939`. Das war der echte Code-Defekt. Rollback auf `0.12.33` (13:58, `DEPLOY_OK 889B51659F0E…`).
3. **0.12.35 erster Deploy (16:51):** Der lokale Doctor kannte die Modellmenge nur für `0.12.29`–`0.12.34`; bei `0.12.35` blieb `expectedModelIds` `null` und der Auth-/Modellcheck schlug fail-closed fehl. Automatischer Rollback auf `0.12.33`. Das ist ein Check-Daten-Defect im lokalen `doctor.ps1`, kein Binärdefekt.
4. **Korrektur:** `doctor.ps1` erhält `'0\.12\.35'` mit demselben 10-Modell-Satz (`auto` + 9 Brains inkl. `venice`). Der erneute vollständige Deploy lief grün (siehe oben).

Anmerkung: `doctor.ps1` liegt außerhalb des Git-Repos in `C:\Users\lonov\Desktop\spielewiese`; die Änderung ist eine lokale Ops-Anpassung und kein Repo-Commit.

## Verifikation im Produktivstand

```powershell
webagent.exe --version
# webagent 0.12.35 (aae4434ef)

Select-String -Path state.json -Pattern 'binary_sha256|binary_version'
# "binary_sha256": "C9F1863F9143...",
# "binary_version": "webagent 0.12.35 (aae4434ef)",

Invoke-RestMethod http://127.0.0.1:8788/health
# {"service":"webagent-provider-bridge","status":"ok"}
```

Zusatz: `doctor.ps1` grün (23/23), `test-bridge.ps1` grün (9/9), manuelle 25.939-Zeichen-Probe `EXIT=0`.

## Grenzen / Nicht-Behauptungen

- Der volle Live-Autoresearch→Coder→Reviewer→GitHub/Doku-Pipeline-Lauf wurde **nicht** ausgeführt. Vorliegen sind nur `live-hub-review-ok.md` (Teilstrecke, 2026-12-12) und `session-context-smoke.md` (v0.12.28). Es wird kein `live_review_ok` für die Pipeline behauptet.
- `0.12.34` ist nicht deployed und durch `0.12.35` ersetzt; die Release existiert weiterhin auf GitHub.
- Kein Force-Push, kein History-Rewrite; Rückgaben als neue Commits.
- Keine Secrets/Tokens in Doku oder Logs.
- Der volle Root-`cargo test --lib` war lokal durch fehlendes `dlltool.exe` blockiert; die Crate-Libs und der GitHub-Release-Lauf sind grün.

## Rollback / Recovery

- Backup der vorherigen `0.12.33`-EXE: `backups\deploy-20261221-165102\webagent.exe` (und ältere Backups).
- Rollback erfolgt immer über `deploy-release.ps1` mit der alten EXE und `-Version v0.12.33`; `state.json` wird dabei auf den alten SHA/Version zurückgesetzt. Der Deploy-Skript hat bei beiden fehlgeschlagenen Versuchen automatisch zurückgerollt.

## Verwandte Belege

- `docs/proofs/T-1062/merge-wave-20261221.md` — Merge-Welle, Konfliktauflösung, Gates.
- `docs/proofs/T-1062/README.md` — DoD, Team-Pipeline, Grenzen.
- `docs/proofs/T-1062/live-hub-review-ok.md` — Teilstrecke Live-Hub (2026-12-12).
- `docs/proofs/T-1062/session-context-smoke.md` — Session-Kontext (v0.12.28).
- `docs/CURRENT_WORK.md` / `.json` — Top-Level-Status und `t1062_merge_wave.publish_state = deployed`.
- `docs/TASKBOARD.json` / `.md` — T-1062 `done` mit Merge-/Release-/Deploy-Feldern.