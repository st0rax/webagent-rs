## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/account-email-align` → 0.12.17 (Email-Probe + globale
  account-N↔Mail-Ausrichtung; Qwen/Deepseek LoginRequired-False-Positives).
- **Basis:** master `f361eb1` (nach 0.12.16 / PR #213 docs).
- **Aenderung:** `email_order.json`; Status richtet Profile so aus, dass
  `account-N` überall dieselbe Mail hat (Seed: ChatGPT-Reihenfolge); bessere
  Async-Mail-Extraktion (Clerk/`auth`, mehr Openers/Endpoints); Qwen/Deepseek
  `login_button` ohne breites `text=Log in`/`Sign up`.
- **Naechste sichere Aktion:** Commit → Push → PR → Merge → Tag `v0.12.17` →
  Release-Asset → Spielewiese. Danach Launcher neu → **Status**.
- **Historie:** 0.12.16 unterhalb.

## 2026-12-12 - Account-Email Align + Probe (0.12.17) — IN PROGRESS

- Globale `data/accounts/email_order.json` (Seed aus ChatGPT-Slots).
- Status-Ende: `align_all_brains_to_email_order` (Profil-Dirs umhängen).
- Launcher: Button „Accounts ausrichten“, Anzeige `display_n`.
- Qwen/Deepseek: Login-Selektoren gehärtet; Sticky+Retry gegen 6→0.
- Probe: Storage/`auth` nicht mehr blind überspringen; mehr Profil-Openers.

## 2026-12-12 - Account-Email False-Positives (0.12.16) — Ship-Welle DONE

- Merge PR #212 `b5d950e`; Tag `v0.12.16`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.16
- Spielewiese `DEPLOY_OK` `deploy-20261212-035355`; Profile unangetastet.
- `plausible_account_email` + JS-Junk-Filter; Status räumt unplausible Mails.

## 2026-12-12 - Launcher Account-Pool + Prefer-logged-in (0.12.15) — DONE

- Merge PR #211 `ce167da`; Tag `v0.12.15`; Spielewiese `deploy-20261212-025548`.
