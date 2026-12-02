# T-1029 Live-Proof Results (2026-12-02)

## Setup

1. Branch `fix/T-1029-large-prompt-fill` (uncommitted fix present).
2. Stopped pre-fix bridge PID 1860 on `127.0.0.1:8788`.
3. `cargo build --locked --features webview` → `target\debug\webagent.exe`
   (mtime after sources; strings `Composer-Inhalt unvollstaendig`,
   `missing_suffix_to_append` present).
4. Restarted:
   `webagent api serve --brain auto --headless --timeout-secs 180`
   (PID 15428, listen `:8788`).
5. `GET /health` → 200; `GET /v1/models` (Bearer) → 200, includes
   `webagent/chatgpt`.

## Runs (`POST /v1/chat/completions`, model `webagent/chatgpt`)

Prompt shape: instruction + pad of `a` + trailing control token; exact
`prompt_len` = requested size.

| Size | Token | HTTP | Latency | Token in reply | ContentCheck |
|---:|---|---:|---:|---|---|
| 75 000 | `CTRL-T1029-75K-042460` | 200 | 54293 ms | yes (reply exact token) | no |
| 80 000 | `CTRL-T1029-80K-462643` | 200 | 58217 ms | yes (reply exact token) | no |

## Verdict

Live 75k/80k **passed** against the Fixed-Binary bridge. No invented success.
No API key or secrets recorded in these artifacts.
