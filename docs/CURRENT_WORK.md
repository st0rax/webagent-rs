## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/email-order-fill` → **0.12.20**
- **Status:** bis **4 Brains parallel** (Kaskade); Pool-Checkbox nur
  Registry-Refresh; Anzeige stabil `account-N` (kein 1/2/3/6/7/7);
  ↻ pro Brain; Start-Skip &lt;3 Tage.
- **E-Mail:** Fill aus `email_order` nach `acct-N`; Junk
  `workspacesamples.dev` raus.
- **Release live:** [v0.12.19](https://github.com/st0rax/webagent-rs/releases/tag/v0.12.19)
  (venice + Update-SHA-Gate). 0.12.20 folgt nach Merge.
- **Update:** `.sha256` ~93 B OK (`SMOKE_OK`). 0.12.17/18: einmal manuell EXE.
- **Policy:** kein Spielewiese-Deploy.
- **Naechste Aktion:** Tests → PR → Tag `v0.12.20`.

## 2026-12-12 - Email-Order-Fill (0.12.20) — READY FOR PR

Belege: `same_N_logged_in=True` (lokale Registry), Fill/Junk-Tests,
`launcher_html_is_embedded` (Pool `false` + TTL + ↻ + stabile account-N),
`sha256_*` + Live-`SMOKE_OK` auf v0.12.19 (93 B), venice in BRAIN_TABLE,
Status-Kaskade `STATUS_BRAIN_PARALLEL=4`.

