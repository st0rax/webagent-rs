> **Referenz:** historischer Live-Status aus 2026-12-12 (Archiv/Referenz, kein aktiver Betriebsstaat).

# T-1062 Live Hub — Stand 2026-12-12 Abend

## Erreicht
- Live2 (`20261212-184518-launcher-18264`): autoresearch→coder→Findings→**REVIEW_OK** (19:23:48, `review_ok=true`). Beleg: `live-hub-review-ok.md`.
- Account-Failover claude/mistral mehrfach belegt.
- Code: Bridge-Harness-Framing, Escape/Dismiss ABSENDE, Transcript-Gate (neueste Reviewer-Antwort), Taskboard Branches/Mirror, `.review_pool*` entfernt. Unit-Tests grün.

## Offen (Ship∥Docs)
- Live2 danach ABSENDEKNOPF auf ChatGPT.
- Live3: Gate erzwang Re-Review; Findings; Claude Composer-Timeout.
- Live4: Crash `0xc0000409` beim WebView-Start.
- Live4b: mistral Kontingent + ChatGPT Composer fill 1/5817 → 502.
- Live5: Parent hing nach Child-Crash (WerFault) vor Browser-Log.

## Nächster Schritt
WebView-Start nach Kill härten / länger settlen; mistral acct-6 (brain-lock cleared); Closeout Review→github∥docs wenn ChatGPT-Send stabil.