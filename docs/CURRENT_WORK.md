## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** fix/controller-test-compile — **Head:** c0c66fb (merged via PR #184)
- **Status:** Alle 163 Taskboard-Tasks done. Phase-22 abgeschlossen (T-1053..T-1056).
  autoresearch-self liefert keinen sauberen Durchgang (kimi, qwen, mistral blockieren).
- **Code-Fixes (13 PRs):** build.rs graceful rc.exe skip, Age-Verification BLOCK_PHRASES,
  dismiss_age_gate (qwen), kimi fill fallback + content_check Toleranz, mistral nav timeout 15→30s,
  composer fallback selectors (kimi/mistral/chatgpt/zai), pre-existing test compile fix,
  storax→user test fixtures, T-1053/T-1054/T-1056.
- **Verbleibende Blocker (keine Provider-Limits):**
  - kimi: content_check — Composer-Feld nicht gefunden (Lexical-Fill funktioniert nicht)
  - qwen: Age-Verification-Dialog blockiert (dismiss_age_gate trifft Dialog nicht)
  - mistral: Renderer-Timeout (WebView eingefroren, offscreen)
- **Provider-Limits (akzeptabel):** claude (circuit_open), gemini (circuit_open), zai (capacity)
- **Gemini Login-Problem:** Wiederholte Logins nötig — Session-Persistence-Issue im WebView2-Profil
- **Naechste sichere Aktion:** Browser-level DOM-Debugging für kimi/qwen/mistral Selektoren.
  Ohne live WebView-Sessions können die verbleibenden Issues nicht behoben werden.
- **Gates:** webagent-core 661, webagent-api 201, webagent-transport 287,
  webagent-tui 153 (test-support), webagent-controller 61 — alle grün.
- **Historie:** alles unterhalb.

---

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
