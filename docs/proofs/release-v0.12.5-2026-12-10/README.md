**Referenz.** Release-Beleg v0.12.5 (SMB-Lease-Fix, T-804 cross-host) — Integrator opencode, 2026-12-10.

# Release v0.12.5 (2026-12-10)

## Inhalt

- **PR #176** (Merge `49586f0`, Branch `fix/smb-shared-profiles-host-lease`):
  Swarm-Leases kollidieren nicht mehr, wenn `profiles/` ueber SMB auf zwei
  PCs liegt (`refusing cleanup of profile owned by ...` auf PC2).
  - `SwarmProfileOwner` traegt `host` (sanitized COMPUTERNAME,
    `SWARM_OWNER_VERSION` 1→2; Legacy-v1 parst als `host=None`).
  - `owner_is_reclaimable`: Cross-Host-Reclaim verboten (T-804) — fremder
    Host wird nie reclaimed, auch nicht bei stale heartbeat + lokaler toter
    PID; gleicher Host + tote PID + stale Heartbeat bleibt reclaimbar.
  - `swarm_base_dir_for()`: bei remote `profiles/` (UNC-String oder
    Netzlaufwerk via `GetDriveTypeW` == `DRIVE_REMOTE`) wandern
    swarm-Laufzeit-Leases nach `%LOCALAPPDATA%\webagent\profiles\swarm\…`
    (machine-lokale "temporaere Kopie"); Referenz-Profile bleiben
    shared/read-only. Lokale Setups bleiben unveraendert.
  - Dateien: `crates/webagent-core/src/config/{paths,brains,profiles}.rs`.
- **Banner-Fix inklusive:** PR #175 hatte `docs/AGENTS_QUICK.md`,
  `docs/ONBOARDING.md`, `docs/ROLES.md` ohne Referenz-Banner geliefert —
  `betriebs_markdown_hat_eine_wahrheit` war dadurch auf master UND im
  PR-Merge-Ref rot. Banner ergaenzt in `2f9f0fe` + `9aff483`.
- **Tests lokal:** `cargo +stable-x86_64-pc-windows-gnu test -p webagent-core
  --lib` = **661 passed, 0 failed** (7 neue Lease-/Host-/UNC-Tests),
  clippy clean. `cargo fmt` nachgezogen (`6751911`).

## CI PR #176

Run `48438826852` + `48438826835`: alle 5 Checks **pass** (build & test,
Windows volle Features, Linux WebView, Android aarch64, dependency audit).
Erste zwei Laeufe rot: rustfmt-Diff, dann fehlende Banner (siehe oben).

## Release

- Bump-Commit `14bf423` (Cargo.toml + Cargo.lock 0.12.5);
  `scripts/verify-release-version.ps1 -Tag v0.12.5` OK.
- Tag `v0.12.5` gepusht; Release-Workflow Run `48439651909` **success**
  (7m4s), alle Jobs gruen.
- GitHub Release v0.12.5 (Latest); Windows-Asset
  `webagent-windows-x86_64.exe` SHA-256
  `b955c7b91d2497fa6a99f7e5096da72cab9924afa5c900bba506599cd10ba540`
  = `webagent 0.12.5 (14bf4234a)`; `WebView2Loader.dll` unveraendert
  (`465a7ddf…ea0a6f`).
- Deploy-Beleg: `docs/proofs/deploy-smb-lease-2026-12-10/`.
