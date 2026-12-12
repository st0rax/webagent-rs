# Deploy Spielewiese — Launcher 0.12.17 (2026-12-12)

**Referenz.** Ship-Welle nach PR #214 (account-N↔email align + probe harden).

## GitHub

- Merge: `f5faf27` (PR #214)
- Tag: `v0.12.17`
- Release: https://github.com/st0rax/webagent-rs/releases/tag/v0.12.17
- Windows Asset SHA-256 `A1FA4A36C6EF34A1445A1588B2988922288867C5886CB779A5971F3BC6ED2268`
- `--version`: `webagent 0.12.17 (f5faf279d)`

## Spielewiese

- `deploy-release.ps1 -SourceExe <release-asset> -Version v0.12.17 -SkipVerify`
- `DEPLOY_OK` 2026-12-12 04:34:02
- Backup `deploy-20261212-043356`
- Profile: Align hängt Dirs um (gleiche Mail → gleiches account-N); kein Wipe
