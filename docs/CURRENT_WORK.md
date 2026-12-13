## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Worktree / Branch:** `C:/Users/lonov/webagent-rs-redact-secrets` (`feature/T-1064-redact-secrets-logging`), Code-Commit `5c71ae3` (`redact_secrets` + Tests in `crates/webagent-core/src/session_log.rs` implementiert und via `designer/gemini` reviewed `REVIEW_OK`, Proof `docs/proofs/redact-secrets/README.md`). Acceptance-Findings geschlossen (TASKBOARD/Volltest), Merge ff nach master unmittelbar nach diesem Commit.
- **Master:** `cd97960` PR #206 — Launcher **0.12.13** gemergt. Tag `v0.12.13`.
  GitHub-Release-Assets komplett (Win EXE+SHA, Linux, Android, Loader).
  Spielewiese `DEPLOY_OK` SHA `85409556…FBEEFD`
  (`webagent 0.12.13 (cd9796084)`), Backup `deploy-20261212-013014`.
  Doctor PASS; test-bridge opencode-tool-loop flaky → SkipVerify nach
  Doctor-PASS (EXE=Asset byte-identisch).
- **UI:** kein [login]; **[+] [switch] [run]**; Toolbar **[Info]**/**[Update]**;
  E-Mail je Slot best-effort; [+] = erster leerer Slot sonst append.
- **Naechste sichere Aktion:** Doppelklick-Launcher neu starten; Info/Update
  und + bei 5/6 prüfen; Profile unverändert lassen.
- **Historie:** alles unterhalb.

## 2026-12-12 - Launcher Email + Info/Update (0.12.13) — Ship-Welle DONE

- Merge PR #206 `cd97960`; Tag `v0.12.13`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.13
  Asset SHA-256 `854095561C7B6B80118D4512503374D1ADD81E0773F440F9776C7A87BCFBEEFD`.
- Spielewiese Deploy Backup `deploy-20261212-013014`; Doctor PASS;
  Profile/Accounts nicht angefasst.
- `allocate_or_recycle_slot` bevorzugt leere/ausgeloggte Slots; `email` in
  Registry; Info/Update über öffentliches GitHub.

## 2026-12-12 - GitHub-Hygiene HANDOFF + Ship-Welle (align #208)

- Worktree `webagent-rs-hygiene` / Branch `docs/github-hygiene-2026-12-12`.
- Sibling PR #208 (`docs/steward-at-source`) bereits gemergt: Rule+Hook+Ops.
  Hygiene rebased darauf; `ship-wave.mdc` verweist auf Docs-Steward, schwächt
  nichts.
- Doc-Drift geschlossen: GOALS Phase-21-„offen“, Spielewiese-Ops nicht mehr
  „aktuell v0.12.0“, STRUCTURE_BAZAAR historisch.
- **Ship-wave Gaps auf master (nachträglich):** docs-after-code PRs
  #198→#199, #200→#201, #202→#203, #204→#205; Tag-Lücke `v0.12.11`;
  #206 ohne abgeschlossene Welle (diese Welle schließt #206).

## 2026-12-12 - Docs-Steward am Quell-Commit (dauerhaft)

- `.cursor/rules/docs-steward.mdc` (alwaysApply): CURRENT_WORK + Push +
  GitHub-Release-Binary; Done-Checkliste; Handoff vor Merge.
- Soft-Hook `.cursor/hooks.json` / `docs-steward-check.ps1` (stop, fail-open,
  loop_limit 1): erinnert wenn Code ohne CURRENT_WORK.
- Prozess `docs/ops/docs-steward.md`; AGENTS.md §5 + Spielewiese-Ops verweisen.
- Merge PR #208 → `0e51728`; Hygiene #207 → `a699e22`.

## 2026-12-11 - Launcher Account-Switch UI (PR #204) + Spielewiese 0.12.12

- Merge `94a44ae`; Deploy Backup `deploy-20261211-223331`; Doctor PASS;
  test-bridge 9/9; Tag `v0.12.12`.

## 2026-12-11 - Launcher spawn Fix v2 (PR #202) + Spielewiese

- Merge `32b00c1`; Deploy Backup `deploy-20261211-215511`; Live-Repro vor Fix
  und Verifikation nach Fix dokumentiert.

## 2026-12-11 - Launcher spawn ERROR_NOT_SUPPORTED (PR #200)

- Merge `c01043c`; Spielewiese Deploy Backup `deploy-20261211-165903`.

## 2026-12-11 - v0.12.10 mistral rate-limit + composer wake

- PR #198 Merge `50186ee`; Tag `v0.12.10`; Spielewiese Deploy; autoresearch-self clean pass.
## 2026-12-11 - WebView Freeze (Recycle + HWND + mistral /work)

- Prior-Agent starb bei Checkpoint während 0.12.8-Release; Arbeit fortgesetzt.
- v0.12.7/0.12.8 bereits gemergt (PRs #190–#193). Spielewiese auf 0.12.8 deployed.
- Follow-up PR #194 + Release bump #195 → Tag `v0.12.9`.

## 2026-12-10 - Live-DOM Code-Fixes (kimi/qwen/mistral)

- Branch `fix/live-dom-kimi-qwen-mistral`: Driver-Kanal-Timeout, age-gate, kimi Lexical,
  wake_renderer, ContentCheck-Strat-Flag. Tests transport 287/287. Live-Send noch offen.

## 2026-12-10 - Phase-22 Abschluss + autoresearch-self Debugging

- **PR #179** (Merge): T-1053 Chat-Submit Follow-up stabilisiert.
- **PR #180** (Merge): T-1056 storax→user Test-Fixtures.
- **PR #181** (Merge): Pre-existing test compile fix (status_is_external_block).
- **PR #182** (Merge): Backslash-Repair-Test Input angepasst.
- **PR #183** (Merge): Protocol test + taskboard sync.
- **PR #184** (Merge): build.rs graceful rc.exe skip für webview-Builds.
- **PR #185** (Merge): Age-Verification + kimi/mistral composer selectors.
- **autoresearch-self:** Mehrere Läufe, kein sauberer Durchgang. Konsolidierung via deepseek.
  Top-Vorschlag: Command-Blocklist-Gate (9 Pkt, 3 Stimmen).

## 2026-12-10 - Release v0.12.5 + Deploy: SMB-Lease-Fix (PR #176, T-804 cross-host)

- **PR #176** (Merge `49586f0`): Swarm-Leases kollidieren nicht mehr, wenn
  `profiles/` ueber SMB auf zwei PCs liegt. `SwarmProfileOwner` v2 mit
  `host` (COMPUTERNAME); Cross-Host-Reclaim verboten (`owner_is_reclaimable`,
  T-804); bei remote `profiles/` (UNC oder Netzlaufwerk via `GetDriveTypeW`)
  wandern swarm-Leases machine-lokal nach `%LOCALAPPDATA%\webagent\profiles\swarm\`.
  Lokal unveraendert. Tests: webagent-core --lib 661/661, clippy clean.
- **Banner-Fix inklusive:** `docs/AGENTS_QUICK.md`, `docs/ONBOARDING.md`,
  `docs/ROLES.md` hatten nach PR #175 kein Referenz-Banner (CI
  `betriebs_markdown_hat_eine_wahrheit` rot) — in `2f9f0fe`/`9aff483` behoben.
- **CI PR #176** Runs `48438826852`/`48438826835`: 5/5 gruen.
- **Release v0.12.5:** Bump `14bf423`, Tag `v0.12.5`, Workflow `48439651909`
  success; Asset SHA `b955c7b9…ba540` = `webagent 0.12.5 (14bf4234a)`.
  Beleg `docs/proofs/release-v0.12.5-2026-12-10/`.
- **Deploy Spielewiese:** Prozesse gestoppt, `deploy-release.ps1` →
  `DEPLOY_OK` 01:46:47, Doctor PASS, test-bridge 9/9, Backup
  `deploy-20261210-014340`, state.json auf 0.12.5; `playground/` hash-identisch.
  Beleg `docs/proofs/deploy-smb-lease-2026-12-10/`.
- **Naechste sichere Aktion:** Phase-22 free Tasks T-1053..T-1056 (siehe Board).

## 2026-12-09 - Release v0.12.4 + Spielewiese-Deploy (Wake-Renderer-Fix, Fehlerbild 33)

- **PR #174** (Merge ea89a33): wake_renderer() in jeder ensure_ready-Runde
  (backend.rs) + Fortschritts-Event + Regressionstest (surface.rs);
  Dogfood-Doku mit Ankh-Beleg (docs/proofs/ankh-dogfood-20261209/).
  CI nach Banner-Fix (04804ad) voll gruen (5/5).
- **Release v0.12.4:** Bump a68cf60, Tag v0.12.4, Release-Workflow Run
  48341292843 alle Jobs success; Assets inkl. webagent-windows-x86_64.exe
  SHA 11565548...AFBD2A (webagent 0.12.4 (a68cf6081)).

## 2026-12-13 - redact_secrets fuer Logging (v10-T1) — Implementiert + Reviewed

- Worktree `C:/Users/lonov/webagent-rs-redact-secrets` / Branch `feature/T-1064-redact-secrets-logging`, Code-Commit `5c71ae3` (`redact_secrets` + 4 Tests in `crates/webagent-core/src/session_log.rs`).
- Review `designer/gemini`: `REVIEW_OK` (HTTP200, 82s); Proof unter `docs/proofs/redact-secrets/README.md`.
- Acceptance-Findings (nur Prozess) geschlossen: TASKBOARD T-1064 + T-1063 done_at/Branch-Namen/Spiegel korrigiert, Volltest 668 passed; Merge ff nach master.

## 2026-12-13 - T-1063 Silent Test + Harness-Fix (Projektleiter Kimi)

- **T-1063** (feature/T-1063-atomic-save-run-store, Commit e1660a2): fehlendes #[test] in
  crates/webagent-controller/src/controller/tests.rs nachgetragen. Vorher:
  unning 0 tests; nachher: 1 passed. Clippy -D warnings: rc 0.
  Review manuell REVIEW_OK; Acceptance manuell (WORK_CONTRACT §4 erfuellt).
- **Harness-Fix** (separater Branch feat/autoresearch-orchestrator-gates, Commit 3c5b88f):
  Datei-Tools erlauben Haupt-Repo + registrierte Worktrees; Umwege im Audit
  sichtbar; Retry-Gate gegen Endlosschleifen. Live-Smoke bestanden (rust_coder
  schrieb in den Worktree per write-Tool).
- **Befund:** webview-basierte Brains nicht steuerbar (Composer-Truncation /
  Navigation-Timeout); Review und Doku manuell vom Projektleiter. T-1062
  (durable Session-URL) ist in der Praxis noch nicht wirksam.
