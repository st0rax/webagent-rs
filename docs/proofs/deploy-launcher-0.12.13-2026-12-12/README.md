# Deploy Spielewiese — Launcher 0.12.13 (2026-12-12)

**Referenz.** Ship-Welle nach PR #206 (email/smart+/Info/Update).

## GitHub

- Merge: `cd97960` (PR #206)
- Tag: `v0.12.13`
- Release: https://github.com/st0rax/webagent-rs/releases/tag/v0.12.13
- Windows Asset: `webagent-windows-x86_64.exe`
  SHA-256 `854095561C7B6B80118D4512503374D1ADD81E0773F440F9776C7A87BCFBEEFD`
- `--version`: `webagent 0.12.13 (cd9796084)`

## Spielewiese

- `deploy-release.ps1 -SourceExe <release-asset> -Version v0.12.13 -SkipVerify`
  (nach Doctor PASS; opencode tool-loop in test-bridge war flaky)
- `DEPLOY_OK` 2026-12-12 01:30:18
- Backup `deploy-20261212-013014`
- Doctor: `PASS: Setup konsistent`
- Profile/`data/accounts`: nicht angefasst
