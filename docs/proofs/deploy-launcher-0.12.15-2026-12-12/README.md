# Deploy Spielewiese — Launcher 0.12.15 (2026-12-12)

**Referenz.** Ship-Welle nach PR #211 (Launcher 0.12.15).

## GitHub

- Merge: `ce167da` (PR #211)
- Tag: `v0.12.15`
- Release: https://github.com/st0rax/webagent-rs/releases/tag/v0.12.15
- Windows Asset: `webagent-windows-x86_64.exe`
  SHA-256 `3725EAFC8CE5E2B53B2E1EE5DB78E2121E6CBA36B1ECB6825B7990738AD140CE`
- `--version`: `webagent 0.12.15 (ce167da09)`

## Spielewiese

- Erster Deploy-Versuch scheiterte: `webagent.exe` von Prozessen 37056/54128 gehalten (Launcher + Bridge).
- Nach `Stop-Process`: `deploy-release.ps1 -SourceExe <release-asset> -Version v0.12.15 -SkipVerify`
- `DEPLOY_OK` 2026-12-12 02:55:52
- Backup `deploy-20261212-025548`
- Profile/`data/accounts`: nicht angefasst