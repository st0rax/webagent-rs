# T-1030 — measure-limits correctness

## Symptom (Live 2026-12-02)

`measure-limits` endete mit `brain_limits.json` nur fuer chatgpt/claude/deepseek/zai
(untere Schranken 100k/200k). Gemini lief zweimal in ContentCheck
`pasted=32000 expected=99868` und landete **nicht** als Rejected/Grenze —
measure-limits verbuchte das als „kein Laengenproblem". Soft-Cap 24k und
Timeout-Nesting (`webview_recv` 8s < `browser_nav` 15s) verfaelschten weitere
Proben.

## Fixes

1. `WEBAGENT_MEASURE_LIMITS=1` in `cmd_measure_limits` → Soft-Cap aus
   (`max_prompt_chars_for` → `usize::MAX`), Produktion unveraendert.
2. `looks_like_length_rejection` erkennt `prompt_zu_lang`, ContentCheck,
   „gekuerzt"/„Composer enthaelt nur".
3. Default `webview_recv_timeout` 20s (>= nav 15s); Test erzwingt Nesting.
4. Bei `Aborted` kein Persist von Teil-`accepted` (kein Schein-Lower-Bound).
5. Launch-Fehler `0x80070057`/`E_INVALIDARG` mit Profil-busy-Hinweis.

## Gates (2026-12-02)

- `cargo test -p webagent-core --lib brain_limits::` → 15 passed
- `cargo test -p webagent-core --lib timeouts::` → 9 passed (inkl. recv>=nav)
- `cargo test -p webagent-core --lib config::limits::` → 6 passed
- `cargo test -p webagent-transport --lib --features webview profilkonflikt` → 1 passed
- `cargo test -p webagent-core --lib taskboard::tests::taskboard_invarianten` → ok
- `cargo clippy -p webagent-core -p webagent-transport --lib --features webview -- -D warnings` → 0
- `cargo clippy --bin webagent --features webview -- -D warnings` → 0
- Bridge restart: PID 17896, `GET /health` → 200
