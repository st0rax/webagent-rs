**Referenz.** Belegscheibe für T-1023; der laufende Stand steht in `docs/CURRENT_WORK.md`.

# T-1023 — X-Request-Id in `events.jsonl`

**Status:** done (Code-Commit `f5c8292`, Doku `a220ba7`, `d1e2de6`, `17bec54`,
`2c0e843`; PR #119 in `master` gemergt als `a23c8af`, PR #120 als `edfb36e`).
**Datum:** 2026-11-30
**Branch:** `fix/T-1023-request-id-events`
**Release:** `v0.11.12` auf `2c0e843`; Produktiv-EXE
`031F9CF0DF74EF2ED8B5973764E1CB5E90F07A8EEE6AA516C36E5BC76C64F393`,
Backup `deploy-20261130-005650`, Bridge-PID 4812.

## Ausgangslage

T-1022 korreliert die `X-Request-Id` in JSON-Antwort, SSE-Header und
`bench_events`. Der prozessinterne Ringpuffer ist jedoch nicht auslesbar; die
einzige persistierte Quelle ist `brain_score/events.jsonl`. Dort fehlte die ID
bisher — die Korrelation war nur zur Laufzeit belegbar.

## Umsetzung

- `crates/webagent-core/src/brain_score.rs`: threadlokale ID-Ablage mit
  `set_current_request_id`, `current_request_id_opt`,
  `clear_current_request_id`; `Event` bekommt ein optionales Feld
  `request_id` (`skip_serializing_if = Option::is_none`). Ohne
  Request-Kontext bleibt das Feld weg.
- `crates/webagent-api/src/api_bridge.rs`: `set_current_request_id` validiert
  weiterhin (`[A-Za-z0-9._-]`, max. 128 Zeichen) und schreibt in genau diese
  Core-Quelle. `current_request_id()` liest daraus. Damit gibt es **eine**
  ID-Squelle für Header, SSE, Bench-Event und Platte.
- Keine Änderung an Wire-Format, Header-Semantik, Produktiv-Binary oder
  Produktiv-Bridge.

## Belege

- `cargo test -p webagent-core request_id_wird_persistiert`: 1/1. Schreibt in
  eine temporäre Datei und prüft, dass die ID im JSON-Land und nach `clear()`
  **nicht** im nächsten Event steht.
- `cargo test -p webagent-api request_id`: 2/2. Der neue Test
  `request_id_aus_api_landet_in_events_jsonl` setzt die ID über den echten API-
  Setter und findet sie in `events.jsonl` (unter `cargo test` Temp-Datenbaum).
- `cargo test -p webagent-api --test request_id_wire`: 1/1, echter
  Loopback-Socket, JSON/SSE/Bench-Korrelation unverändert.
- Neun Gates über `gates.ps1`, alle Exit 0 — Details in `gates.txt`.

## Nicht getan

Kein Merge in `master`, kein Tag, kein Release, kein Deployment, keine
DeepSeek-Automatik, keine Zugangsdaten ausgelesen oder protokolliert.
