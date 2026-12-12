## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch/PR:** `feat/launcher-account-checkboxes` / [#211](https://github.com/st0rax/webagent-rs/pull/211)
  (**0.12.15** Ship-Welle). Prefer-logged-in ohne Kante `config→account_slots`
  (`prepare_swarm_profile_from` + Caller).
- **Inhalt:** Pool-Checkboxen, klickbares Slot-Login, Prefer-logged-in,
  breitere E-Mail-Probe.
- **Noch offen:** CI grün → Merge → Tag `v0.12.15` → GitHub Release-Asset →
  Spielewiese-Deploy **nur** aus dem Asset.
- **Naechste sichere Aktion:** CI abwarten/mergen; Profile unangetastet lassen.
- **Historie:** alles unterhalb.

## 2026-12-12 - Launcher Account-Pool + Prefer-logged-in + Email (0.12.15)

- **UI:** Switch entfernt. Checkbox vor jeder Account-Zeile = Pool-Mitgliedschaft
  (`POST /api/pool`, Feld `in_pool` in Registry). „nicht angemeldet“ / Status
  klickbar → gezieltes Slot-Login (`mode=slot`). [+] und run bleiben.
- **Resolve:** aktiver Slot = erster eingeloggter Pool-Account (nicht blind
  acct-1). Gilt für Chat, Relay, `from_config`, Swarm-Clone und start evolving
  (`ensure_active_in_pool` vor Spawn).
- **E-Mail:** Sync-DOM (gemini) + Async-Fallback (Storage, `/me`-APIs, kurzes
  Profilmenü) für chatgpt/claude/…; Selektoren `account` in `_generic` +
  chatgpt.
- Cargo `0.12.15`. Unit-Tests: account_slots (pool/prefer), launcher_html,
  account_label prelude. CI-Fix: `cargo fmt` nachgeschoben (`7073712`).

## 2026-12-12 - Launcher Status-Progress (0.12.14) — Ship-Welle DONE

- Merge PR #209 `cc1be56`; Tag `v0.12.14`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.14
  Asset SHA-256 `AEB0365316660A35DA0E70375D3527C4454CFF746FA9BD6BC31CED655AFA13AA`.
- Spielewiese Deploy Backup `deploy-20261212-015911`; Doctor PASS;
  Profile/Accounts nicht angefasst.
- UI: Panel „Status wird geprüft“ mit Fortschrittsbalken + konkretem
  Slot-Probe; NDJSON `plan`/`step`/`brain`/`done`.
- Statuszeile **[→]** Expand (account-N · E-Mail · Zustand); Anzeige
  `acct`→`account` (IDs intern unverändert). E-Mails (z. B. gemini) bleiben.
- Info- und Historie-Panel per demselben Button wieder einklappbar.
- **[start evolving]:** `autoresearch-self --suggestions 3 --top 5
  --consensus-rounds 2` (ohne `--implement`; leichter als CLI 10/10/3).
- **[Historie]:** `data/memory/wiki/self-research-*.md` (Datum/Konsens/Top-1).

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
