## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Master:** `ce167da` PR #211 gemergt. Tag **`v0.12.15`**. GitHub-Release-Asset
  SHA-256 `3725EAFC8CE5E2B53B2E1EE5DB78E2121E6CBA36B1ECB6825B7990738AD140CE`
  (`webagent 0.12.15 (ce167da09)`).
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.15
- **Spielewiese:** `DEPLOY_OK` (Backup `deploy-20261212-025548`). Bridge
  wieder auf `127.0.0.1:8788`. Zwei blockierende `webagent.exe`-Prozesse vor
  Retry gestoppt (Launcher + Bridge).
- **Launcher 0.12.15:** Pool-Checkboxen, kein Switch; klickbares Slot-Login;
  Prefer-first-logged-in; breitere E-Mail-Probe.
- **Naechste sichere Aktion:** Launcher neu starten; Status + Checkboxen +
  E-Mails prüfen; Profile unverändert lassen.
- **Historie:** alles unterhalb.

## 2026-12-12 - Launcher Account-Pool + Prefer-logged-in + Email (0.12.15) — Ship-Welle DONE

- Merge PR #211 `ce167da`; Tag `v0.12.15`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.15
  Asset SHA-256 `3725EAFC8CE5E2B53B2E1EE5DB78E2121E6CBA36B1ECB6825B7990738AD140CE`.
- Spielewiese Deploy Backup `deploy-20261212-025548`; `DEPLOY_OK`;
  Profile/Accounts nicht angefasst.
- UI: Pool-Checkboxen (`in_pool`, `POST /api/pool`); Switch entfernt;
  „nicht angemeldet“ / Zeilen-Status → Slot-Login (`mode=slot`).
- Resolve + Swarm: erster eingeloggter Pool-Slot (`prepare_swarm_profile_from`
  an Callern, keine Kante `config→account_slots`).
- E-Mail: DOM + Async (`/me`, Storage, Profilmenü); `account`-Selektoren.
- CI: fmt, arch ratchet, clippy `blocks-in-conditions` in Folge-Commits.

## 2026-12-12 - Launcher Status-Progress (0.12.14) — Ship-Welle DONE

- Merge PR #209 `cc1be56`; Tag `v0.12.14`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.14
  Asset SHA-256 `AEB0365316660A35DA0E70375D3527C4454CFF746FA9BD6BC31CED655AFA13AA`.

## 2026-12-12 - Launcher Email + Info/Update (0.12.13) — Ship-Welle DONE

- Merge PR #206 `cd97960`; Tag `v0.12.13`.

## 2026-12-12 - Docs-Steward am Quell-Commit (dauerhaft)

- `.cursor/rules/docs-steward.mdc`; `docs/ops/docs-steward.md`; AGENTS.md §5a.