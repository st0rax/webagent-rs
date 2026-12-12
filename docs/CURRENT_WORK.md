## Jetzt (Kurzfassung — Maschine: docs/CURRENT_WORK.json)

- **Branch:** `fix/account-email-false-positives` → **0.12.16**.
  Filter gegen Fake-Mails (`support@anthropic.com`, `user@example.com`) und
  UI-Text („Kontomenü öffnen“); Schrott in Registry wird beim Status gelöscht.
- **Noch offen:** Push/PR/Merge → Tag `v0.12.16` → GitHub-Asset → Spielewiese.
- **Naechste sichere Aktion:** Nach Deploy Status erneut laufen lassen; Claude/
  Mistral-Zeilen prüfen.
- **Historie:** 0.12.15 unterhalb.

## 2026-12-12 - Account-Email False-Positives (0.12.16)

- Claude holte Footer-`support@anthropic.com`; Mistral speicherte
  „Kontomenü öffnen“ als E-Mail.
- `plausible_account_email` + JS-Junk-Filter; Launcher löscht unplausible
  gespeicherte Mails bei Status-Probe.
- Nur echte Nutzer-Mails werden angezeigt/gespeichert (gemini u.ä. bleiben).

## 2026-12-12 - Launcher Account-Pool + Prefer-logged-in + Email (0.12.15) — DONE

- Merge PR #211 `ce167da`; Tag `v0.12.15`; Spielewiese `DEPLOY_OK`
  Backup `deploy-20261212-025548`; SHA `3725EAFC…`.
