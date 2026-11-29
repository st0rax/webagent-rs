**Referenz.** Abgeschlossene Scheibe; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# T-1022 — Request-ID-Korrelation und fail-closed Preflight

**Status:** done (Code-Commits `11abacb`, `415134c`, `2622aa9`, `ade4d56`,
`a9e9cc6`, `556acb4`; Merge von `master` `aa2137a`; Doku-Commits `b9a2060`,
`32db235`, `5020a84` und Format-Fix `bff9795`)
**Datum:** 2026-11-29
**Branch:** `fix/T-1022-request-id-preflight` (konventionsgerecht nach
`taskboard_invarianten_halten`: der Claim-Branch muss die Task-ID nennen; der
ursprüngliche PR-Branch `fix/followup-review-findings` wird deshalb nicht
weiterverwendet)
**Basis:** `629009b0c79b5364735540d05a7a6bea2fbcce8d` (Release `v0.11.10`)

## Auftrag

Eine eingehende `X-Request-Id` soll Antwortheader, SSE-Header und
`bench_events`-Eintrag derselben Verbindung tragen. Ungültige IDs (länger als
128 Zeichen oder Zeichen außerhalb `[A-Za-z0-9._-]`) werden verworfen und durch
eine generierte ID ersetzt. Der Sichtbarkeits-Preflight wird zentral
konfiguriert und bricht bei Fehlern tatsächlich ab; die Bridge gilt nur bei
`SessionState::Ready` als gesund; `selftest --json` muss genau ein
JSON-Dokument liefern.

## Umsetzung

- Basis-Patch: Request-ID-Korrelation, zentraler Preflight-Timeout
  (`WEBAGENT_PREFLIGHT_TIMEOUT_SECS`, Default 15 s), `diagnose`-Retry,
  `selftest` und geordneter Browserpool-Shutdown.
- Review-Follow-up: `surface.rs` ruft `ensure_ready(...)?` und gibt bei
  `SessionState::Error` `Err` zurück — inklusive `stop()` vor dem Early Return.
  `ops.rs` verlangt `SessionState::Ready` für `healthy`. `selftest --json` gibt
  ein einzelnes JSON-Dokument aus. Neuer Socket-Integrationstest
  `tests/request_id_wire.rs`.

## Evidenz

| Prüfung | Ergebnis |
|---|---|
| GNU-Release-Build | Exit 0 |
| `cargo test -p webagent-api --test request_id_wire` | 1/1, echter Loopback-Socket |
| `selftest --json` | eine Zeile, parsebar, `ok=true`, `failures=0`, Exit 0 |
| `selftest` (Menschenmodus) | `SELFTEST_OK` genau einmal, Exit 0 |
| Neun Gates (siehe `gates.txt`) | alle Exit 0 |
| `cargo fmt --all -- --check` | Exit 0 (eigener CI-Paritaetscheck) |
| GitHub CI, Head `bff9795` | 5/5 Check-Runs `success` |
| `check-patch-diff.ps1` (beide Diffs) | `PATCH_DIFF_OK`, Reverse-Check 0 |
| `doctor.ps1` | 20/20, `PASS: Setup konsistent` |
| `agent-permissions-smoke.ps1` | `AGENT_SMOKE_OK`, echte `shell`-Tool-Outputs |
| `token-rotate-safe.ps1` | `Rotation OK` mit echtem Tool-Loop |
| 28 `.ps1`-Dateien | 0 Syntaxfehler |

Die Bridge lief während der Prüfungen ausschließlich auf `127.0.0.1:8788` mit
Bearer-Tokenpflicht. Der Token wird nur über `{file:~/.webagent/api_token}`
gelesen; sein Inhalt erscheint in keinem Beleg, Log oder Backup.

## Nicht-Ziele / Risiken

- Kein Merge in `master`, kein Tag, kein Release, kein Deployment.
- Produktiv-Binary unverändert: SHA-256
  `7EF813D57A42A99A5AE4E59008F3CE476A89334562013C01726B37D7209AD4CC`.
- Die exportierten Diffs wurden vor den Doku- und Format-Commits erzeugt; ihre
  SHAs (`E316B2E4…`, `22DBF3CE…`) bleiben unverändert und sind weiterhin
  reproduzierbar. Wer nur die Diffs anwendet, muss den Format-Fix aus `bff9795`
  zusätzlich übernehmen, sonst bleibt der CI-Schritt `Format check` rot.
- Die automatische Zählung in lebenden Dokumenten („127/127 done“) ist nicht
  hier, sondern beim Merge durch den Integrator nachzuziehen.
- `bench_events::emit` schreibt in 0.11.10 nur in den prozessinternen
  Ringpuffer; die Korrelation ist deshalb per Wire- und Unit-Test belegt,
  nicht über `events.jsonl`.

## Wiederherstellung

Die Branches sind neu und wurden nicht force-gepusht. Rücknahme erfolgt durch
einen neuen, nachvollziehbaren Commit oder durch Löschen der jeweiligen
Feature-Branches — nie durch History-Umschreibung auf `master`.
