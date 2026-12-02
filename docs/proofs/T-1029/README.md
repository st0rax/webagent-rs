# T-1029 — Large-Prompt Composer Fill: Partial-Append + ContentCheck

> **Referenz.** Task proof für T-1029. Er dokumentiert die Code-Änderung und
> den Verifikationsstand; er schaltet nichts live.

- Task: T-1029
- Owner: local/cursor
- Branch: `fix/T-1029-large-prompt-fill`
- Status: Code + Unit-Tests + **Live-Proof 75k/80k bestanden** (2026-12-02)

## Problem

Pi-Session mit ~73k Zeichen: `content_check` Timeout trotz fast vollem
Composer. T-1014 (`composer_holds_text` / Reserve max 256) allein reicht nicht,
wenn der Shortfall ~308 Zeichen beträgt. Chunk-Fehler brachen still ab;
Fallbacks liefen nur bei leerem Feld; Fehlertext „Composer-Feld nicht gefunden"
verwischte Partial-Paste mit Selektor-Miss.

## Änderungen

1. **`composer.rs`** — nach chunked `insert_text` messen; fehlenden Suffix
   nachlegen (`missing_suffix_to_append`); eine Clear+Refill-Reparatur;
   `execCommand` / DOM-set auch bei nachweislicher Unterlaenge (nicht nur leer).
2. **`send.rs`** — Fill-Budget nach `chars().count()`; Fehlertext
   `Composer-Inhalt unvollstaendig (ContentCheck; pasted=… expected=…)`, wenn
   Elementmasse oder Partial-Paste vorliegt; Insert-Wortlaut bleibt für
   fehlenden Selektor.
3. **`relay.rs`** — Marker `composer-inhalt unvollstaendig` als deterministic
   (kein Blind-Retry / keine Pi-Totschleife).

## Unit / Mock

Siehe `gates.txt`. Neue Tests u. a.:

- `missing_suffix_to_append_schneidet_rest_ab`
- `composer_fill_is_short_achtet_reserve`
- `contentcheck_fehlertext_nennt_pasted_und_expected`
- `insert_fehlertext_bleibt_bei_fehlendem_selektor`
- bestehende `fill_composer_chunks_large_prompts` / T-943 ContentCheck grün

## Live-Proof 75k / 80k — PASSED

**Stand 2026-12-02 ~03:15 CET:** Bridge neu gestartet mit Fixed-Binary
`target\debug\webagent.exe` (Build `--locked --features webview`, EXE enthält
`Composer-Inhalt unvollstaendig` / `missing_suffix_to_append`). Alter
pre-fix Prozess auf `:8788` (PID 1860) gestoppt; neuer Serve
`api serve --brain auto --headless --timeout-secs 180` (PID 15428).
`/health` 200; `/v1/models` 200 inkl. `webagent/chatgpt`.

Einzelanfragen an `webagent/chatgpt`, neutraler Fuelltext (`a`×N) +
Kontrolltoken am Prompt-Ende (wie T-935). Keine ContentCheck-Fehler.

| Zeichen | Modell | HTTP | Dauer | ContentCheck | Kontrolltoken |
|---:|---|---:|---:|---|---|
| 75 000 | `webagent/chatgpt` | 200 | 54.3 s | nein | genannt (`CTRL-T1029-75K-042460`) |
| 80 000 | `webagent/chatgpt` | 200 | 58.2 s | nein | genannt (`CTRL-T1029-80K-462643`) |

Rohbelege: `live-75k-meta.txt`, `live-80k-meta.txt`,
`live-75k-response.json`, `live-80k-response.json`, `live-proof-results.md`.

## Grenzen

- Nachweis sind Einzelanfragen mit neutralem Text, kein Pi-Tool-Verlauf.
- Zwei bestandene Laeufe schliessen seltene Fehlschlaege nicht aus.
- Kein Timeout-only-Workaround, keine Kontext-Compaction, kein BYOK.
