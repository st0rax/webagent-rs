# Dogfooding v9 — Autoresearch Top-1: Brain-JSON-Größenlimit

**Status:** Implementierung verifiziert + gemergt; Agenten-Review/Acceptance **ausstehend**
(Pipeline brach nach Coder-Schritt im `max_rounds=48`-Loop ab, s. „Ablauf“).
**Branch:** `feat/brain-json-size-limit`
**Task-ID (Coder):** DOGFOOD-20261213-044159-T1 (aus Autoresearch-Lauf 20261213-044159, Top-1)
**Scope:** `crates/webagent-api/src/browser_inference.rs`

## Änderung

Vor dem Parsen einer Brain-Tool-Antwort wird die Byte-Länge geprüft
(`MAX_BRAIN_JSON_BYTES` = 8 MiB, `parse_brain_json_limited`); Überschreitung liefert
einen Fehler mit nur Ist-/Max-Größe — **kein** Antwortinhalt im Fehlertext
(kein Secret-Leak über Logs). Größenfehler überspringen den JSON-Reparaturweg
(`is_brain_json_size_limit_error` in `parse_response` verdrahtet).
Neue Tests: unter/genau am Limit ok; über dem Limit Fehler ohne Inhalts-Leak.

## Ablauf (was wirklich passiert ist)

1. `teamleiter` (claude) startete Autoresearch (Lauf 20261213-044159, 5/9 Brains),
   Top-1 = JSON-Größenlimit für Brain-Antworten.
2. `rust_coder` (gemini) implementierte im Worktree `webagent-rs-json-limit`
   (Helfer + Inline-Check + Tests), meldete Zwischenstand an teamleiter.
3. **Kein Reviewer-/Docs-/Acceptance-Schritt:** Der Orchestrator erschöpfte
   `max_rounds=48` ohne die Pipeline zu beenden (HTTP 200 nach 3339 s mit
   `Agent-Loop: max_rounds=48 erreicht`). Delegations-Record enthält nur rust_coder.
4. Harness-Befunde beim Verifizieren (Projektleiter):
   - `cargo test` im Worktree scheiterte zunächst an `linker 'link.exe' not found` —
     `rust-toolchain.toml` pinnt `stable` (= msvc-Host ohne VS-Linker). Fix:
     `rustup override set stable-x86_64-pc-windows-gnu` für den Worktree
     (wie in `webagent-rs-atomic-save`).
   - Clippy `-D warnings`: Helper waren dead code (Inline-Check duplizierte die
     Logik). Projektleiter-Verdrahtung in `parse_response` (Helper +
     Größenfehler-Zweig vor Reparaturweg), Verhalten sonst unverändert.

## Belege (nach Verdrahtung, Projektleiter)

```text
cargo fmt --check -p webagent-api                      -> rc 0
cargo test -p webagent-api --lib                       -> 203 passed (rc 0)
cargo clippy -p webagent-api --all-targets -- -D warnings -> Finished (rc 0)
```

Vor Verdrahtung: Tests 203 passed (inkl. 2 neue), Clippy rc 101
(`is_brain_json_size_limit_error`/`parse_brain_json_limited` never used).

## Offene Punkte (ehrlich)

- **REVIEW_OK fehlt** (Reviewer-Brain kam nie zum Zug; Review hier = Diff+Tests+Clippy
  durch Projektleiter). **Acceptance fehlt** (WORK_CONTRACT §4 durch Agenten ausstehend).
- Nächster sauberer Schritt: v10-Lauf mit demselben Ziel oder explizitem
  Review-Dispatch an `reviewer`, sobald dessen Composer-Limit den gerahmten
  Prompt fasst.
- Der `max_rounds`-Loop ist ein Harness-Thema (Orchestrator beendete die Pipeline
  nicht) — als Befund an T-1062-/Loop-Fix angehängt gedacht, nicht in diesem Commit.
