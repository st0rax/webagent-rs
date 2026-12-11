## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Master:** `50186ee` — **v0.12.10** Spielewiese `DEPLOY_OK` SHA `6467EF25…1B52CF`
  (`webagent 0.12.10 (50186eeb9)`), Doctor+test-bridge 9/9, Backup `deploy-20261211-024050`.
- **Mistral-Flakiness (PR #198):** `/work`-Quota-Text „Nachrichten vorerst aufgebraucht“ wurde als
  `timeout_no_message` verbrannt; Composer mountet erst nach Wake. Fix: BLOCK_PHRASES + Breaker-
  Uhrzeitfenster, `div.rich-text-editor`/DE-Send-Selektoren, Wake vor diagnose/new_chat.
- **Live nach Deploy:** diagnose `composer_found=true` `healthy=true`; send_probe `blocked`
  (Quota bis ~16:42, Breaker offen) — Profile unangetastet.
- **Abnahme:** `webagent autoresearch-self --suggestions 3 --top 5 --consensus-rounds 2`
  → EXIT=0, Konsens Platz-1 100% in Runde 1, Wiki `self-research-20261211-014449`.
  mistral/claude via Breaker uebersprungen (Quota bzw. Login-Nachweis); 6 Brains aktiv.
- **Naechste sichere Aktion:** Phase-22 free Tasks; mistral nach Quota-Reset (~16:42) erneut
  `diagnose --send-probe`.
- **Historie:** alles unterhalb.

## 2026-12-11 - v0.12.10 mistral rate-limit + composer wake

- PR #198 Merge `50186ee`; Tag `v0.12.10`; Spielewiese Deploy; autoresearch-self clean pass.

---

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
