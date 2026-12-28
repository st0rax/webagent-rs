# G-003 Lauf g003-20261228-01

> **Referenz.** Laufmanifest für G-003. G-003 bleibt offen. Kein `live_review_ok`.

Stand: 2026-12-28. Task T-1111. Brain `muse`. Host Windows.
Testchat `https://muse.ai/thread/68132a24-52af-4733-90dc-4967300632c2`.
Basis `0048cd36d7d6c6b064264d22780acb3a32d7693f`. Release bleibt `v0.12.35`.
Vor einem späteren Ship wird der Patch-Bump `v0.12.36` benannt. `v0.12.35` wird nicht neu getaggt.

## Stufen

1. Auftrag: T-1111, Docs-only CURRENT_WORK-Abgleich. Gepinnt.
2. Coder: Docs-Diff und lokale Gates. Kein Push und kein Merge in dieser Stufe.
3. Reviewer: unabhängig, noch offen.
4. GitHub-Pfleger: erst nach `REVIEW_OK`. Tag, Release und Deploy nur mit Eigentümer-Freigabe.
5. Dokumentator: erst nach dem GitHub-Schritt auf gemessene SHA-Werte.
6. Kurzfassung: Probe und Selektor-Messung liegen vor. Ship ist nicht gelaufen.

## Messung

- Login erkannt. Relay blieb auf dem Testchat. Antwort `MUSE_PROBE_OK`.
- Leerer Composer: `composer`, `attach_button`, `assistant_message`, `login_indicator` treffen. `send_button` trifft nicht, weil der Senden-Knopf erst nach Text erscheint.
- Gefüllter Composer, nicht gesendet: `send_button` trifft `[data-pel-click='chat_send_message']` und `button[aria-label='Senden']`.
- Owner-CSS-Pfad trifft leer und gefüllt nicht.
- `new_chat_button` traf in dieser Messung nicht.
- iframes 0, shadow hosts 1.
- Messung JSON SHA-256 `eebe2cc4e2609f5ffd8a63cbfce71cecc4a2a9a45090ceca077e882bd3f5f2af`
- Leere Struktur SHA-256 `2f0d5547ab5c7ae4a9218b81c6774f569860bfa0a9582bba9e50447df49e980e`
- Gefüllte Struktur SHA-256 `680d4f3cc7eace1634bc0b14ab0b5d7a925b04bfcea0a027924ad918a39ef793`
- `muse.json` SHA-256 `557ef68030cf07f4bb6ad054830109f31548903bd28a50c1801e83f4f098b906`

## Stop

Kein Tag, Release oder Deploy. Keine Credentials, Cookies oder Chat-Inhalte.
