## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Master:** `f5faf27` PR #214. Tag **`v0.12.17`**. Asset SHA-256
  `A1FA4A36C6EF34A1445A1588B2988922288867C5886CB779A5971F3BC6ED2268`
  (`webagent 0.12.17 (f5faf279d)`).
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.17
- **Spielewiese:** `DEPLOY_OK` Backup `deploy-20261212-043356`.
- **Fix:** `email_order` + Profil-Ausrichtung (gleiche Mail = gleiches
  account-N); reichere Mail-Probe; Qwen/Deepseek ohne false 6→0.
- **Naechste sichere Aktion:** Launcher neu starten → **Status** (richtet
  chatgpt/claude/gemini aus; Mails bei mistral/… nachziehen).
- **Historie:** 0.12.16 unterhalb.

## 2026-12-12 - Account-Email Align + Probe (0.12.17) — Ship-Welle DONE

- Merge PR #214 `f5faf27`; Tag `v0.12.17`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.17
- Spielewiese `DEPLOY_OK` `deploy-20261212-043356`; Profile nur per Align
  umgehängt (kein Wipe).
- Globale `email_order.json`; Status-Ende richtet Profile; Qwen/Deepseek
  Login-Selektoren gehärtet.

## 2026-12-12 - Account-Email False-Positives (0.12.16) — Ship-Welle DONE

- Merge PR #212 `b5d950e`; Tag `v0.12.16`; Release
  https://github.com/st0rax/webagent-rs/releases/tag/v0.12.16
- Spielewiese `DEPLOY_OK` `deploy-20261212-035355`; Profile unangetastet.
- `plausible_account_email` + JS-Junk-Filter; Status räumt unplausible Mails.

## 2026-12-12 - Launcher Account-Pool + Prefer-logged-in (0.12.15) — DONE

- Merge PR #211 `ce167da`; Tag `v0.12.15`; Spielewiese `deploy-20261212-025548`.
