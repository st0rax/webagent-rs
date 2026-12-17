> **Referenz** — Aktueller Diagnosebeleg für den gehärteten Panic-Hook; kein abgeschlossener Dogfooding-SDLC-Lauf.

# Panic-Hook: Fail-Fast-Diagnose 2026-12-13/14

## Scope

This is an OpenCode supervisor infrastructure repair on branch
`fix/supervisor-panic-diagnostics`, based on `origin/master` at
`6366324cc18df8ff212cb4f54e906056443ca7ee`. It is **not** a completed
WebAgent dogfooding SDLC run and does not claim one.

The supervisor session used **MiniMax-M3.1-Flash**, not the “Mistral Large 4”
model named in the original goal. That difference must also be disclosed in
the eventual SDLC completion report.

No `webagent.exe` launcher was started after the reported popup before explicit
approval. The user subsequently approved one controlled `teamleiter` smoke of
the isolated local release artifact. That approved smoke is documented below;
it was not a deployment, publication, or completed dogfooding SDLC run.

## Incident evidence

- Windows Application event 1000, `2026-12-13 23:12:58`:
  - process: `C:\Users\lonov\webagent-rs\target\release\webagent.exe`
  - exception: `0xc0000409` (Rust/Windows fail-fast)
  - fault offset: `0x00000000002d79fc`
- Static PE mapping of that exact binary:
  - containing function: RVA `0x2d76e2..0x2d7a4b`
  - fault instruction at `0x2d79fc`: `int 0x29`
  - the same code path contains the runtime string
    `thread panicked while processing panic. aborting.`
- Therefore the Windows popup was a secondary panic while a panic was already
  being handled. The offset alone does **not** identify the original panic.

## Defect in the existing hook

`webagent-core::bench_events::install_panic_hook` wrote to stderr with
`eprintln!` before persisting the panic event. `eprintln!` panics if the
stderr write fails (for example a closed/broken pipe). The hook then called
the previous default hook. Consequently a primary panic could be replaced by
an unlogged secondary panic and the process could terminate with
`0xc0000409` before the primary cause reached the session log.

Calling the previous hook inside `catch_unwind` was explicitly rejected: a
regression iteration showed that a panic raised by a hook still reaches Rust's
double-panic abort path (`0xc0000409`, with Windows Error Reporting active)
even when the call site uses `catch_unwind`.

## Repair

### Panic hook

`crates/webagent-core/src/bench_events.rs` now:

1. attempts session persistence before touching stderr;
2. fills the in-memory bus only after the persistence attempt;
3. acquires the stderr lock only in the final sink and writes with the
   fallible `writeln!` API, ignoring only the IO result;
4. does **not** invoke the previous hook;
5. reports thread name, panic location, payload, and optionally its own
   backtrace;
6. installs the process-global hook once with `OnceLock::get_or_init`; a
   failed initializer remains retryable. Tests that need to replace the
   hook run in isolated child processes, so the main test process keeps its
   harness hook;
7. bounds the diagnostic detail to 6000 characters by default.
   `WEBAGENT_FULL_LOG` disables that bound; `RUST_BACKTRACE=1` or `full`
   enables the optional backtrace.

The primary panic text and payload remain present in the stderr fallback even
when session persistence fails.

### Session persistence and status

`crates/webagent-core/src/session_log.rs` now distinguishes four outcomes for
the two session sinks (human-readable `.log` and structured `.jsonl`):

- `Persisted`: both sinks accepted the event;
- `Unavailable`: no session has been initialized;
- `Partial`: one sink accepted the event and the named other sink failed;
- `Failed`: both sinks failed.

On the panic-hook path, bench-event write and flush errors are propagated
into the fallback status instead of being silently discarded. The fallback
prints the corresponding `SESSION-PERSIST UNAVAILABLE`, `PARTIAL`, or
`FAILED` marker, including the failed sink and error. The public
`append_bench_event(&BenchEvent) -> ()` signature remains unchanged for
semver compatibility; that compatibility wrapper and `append_meta` continue
to discard their internal status, while the panic hook uses the checked
path.

## Regression coverage

The focused `bench_events` test set contains **13 passing tests**, including:

- a failing stderr writer must not panic;
- the injected order is proven as session persistence → bus → stderr;
- a persistence error remains visible while the bus is still filled;
- the fallback retains the primary panic text and payload;
- an isolated child process closes the stderr pipe's read end before the
  primary panic, exits with code 101 rather than FAST_FAIL `0xc0000409`, and
  writes the panic event plus payload and backtrace to the real session JSONL;
- the previous hook is proven not to run by giving it a distinct exit code 42;
- the global bus-hook test runs in an isolated child process, has a
  15-second timeout, and proves via an explicit handshake plus the test
  harness count that exactly the intended test ran.

Three `session_log` tests cover persistence-state reporting:

- a missing session is reported as `Unavailable`;
- real read-only file handles exercise `Persisted`, both `Partial` variants,
  and `Failed`;
- deliberately poisoned session mutexes exercise the same state matrix,
  including the poisoned-lock error text.

## Independent review

A separate read-only reviewer checked the implementation, tests, and proof. The
initial review found no P0, P1, or P2 issue and raised four P3 hardening
points. Those were implemented and the focused tests remained green. The
follow-up found no further code defect; its remaining P2/P3 findings were that
the release artifact and the core test counts predated the P3 changes. The
clean release rebuild and final serial core run documented below resolve those
two evidence gaps.

## Verification

Executed with:

```text
RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu
CARGO_TARGET_DIR=C:\Users\lonov\AppData\Local\Temp\opencode\webagent-rs-origin-fix-target
```

Results on 2026-12-14:

- `cargo fmt --all -- --check`: exit 0
- `cargo test --locked -p webagent-core bench_events --lib`: **13 passed, 0 failed**
- `cargo clippy --locked -p webagent-core --all-targets -- -D warnings`: exit 0
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: exit 0
  after repairing two pre-existing test-gate findings on `origin/master`:
  the canonical run-status assertion is now actually registered as a
  `#[test]`, and the launcher test uses `slice::contains` directly.
- targeted gate tests:
  - `session_state_run_status_uses_canonical_run_store_values`: 1 passed
  - `launcher_html_is_embedded`: 1 passed
- `cargo test --locked -p webagent-controller --lib`: **62 passed, 0 failed**
- `cargo test --locked -p webagent-webui --lib`: **73 passed, 0 failed**
- `cargo test --locked --lib`: **26 passed, 0 failed**
- `cargo test --locked -p webagent-core --lib -- --test-threads=1`:
  **682 passed, 1 failed**. The sole failure is the pre-existing taskboard
  invariant for the historical branch name
  `feat/T-1059-launcher-grok-bot` (invalid prefix). This failure is in
  `taskboard.rs` / `docs/TASKBOARD.json` and is unrelated to the panic-hook
  change.
- `cargo test --locked -p webagent-core session_log::tests::persistenzstatus --lib`:
  **2 passed, 0 failed**
- `cargo check --locked --workspace --all-targets --no-default-features`: exit 0
- `cargo check --locked --workspace`: exit 0
- `cargo build --locked --release -p webagent -j 1`: exit 0; final
  post-review clean rebuild from the patched worktree **14m 50s**

### Build artifact

- WinLibs archive:
  `winlibs-x86_64-posix-seh-gcc-14.1.0-mingw-w64ucrt-11.0.1-r1.zip`
- locally computed and official `.sha256` value:
  `3842c90a683010249eddffa5baba60fcfa277d1ebefd86946299b1436f4c89ca`
- release artifact:
  `C:\Users\lonov\AppData\Local\Temp\opencode\webagent-rs-origin-fix-target\release\webagent.exe`
- build timestamp: `2026-12-14T02:30:15.9852046Z`, newer than the
  final `bench_events.rs` and `session_log.rs` source changes
- size: `12,294,656` bytes
- SHA-256:
  `712b5245326512617cff34f80b5f8ddfce0e3fd919b22077083118b87198e450`
- a static string scan of that exact binary confirms the new
  `SESSION-PERSIST UNAVAILABLE`, `SESSION-PERSIST PARTIAL`, and
  `SESSION-PERSIST FAILED` diagnostics as well as `stack backtrace:`
- the Windows runtime also requires the adjacent x64
  `WebView2Loader.dll`. The isolated target had lost that sidecar by the time
  the smoke was run; a direct launch then exited before Rust `main` with
  `0xC0000135` (`STATUS_DLL_NOT_FOUND`). The exact x64 DLL from Cargo registry
  package `webview2-com-sys 0.33.0` was restored next to the unchanged EXE:
  size `165,336` bytes, SHA-256
  `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`.
  `webagent --version` then exited 0 and the launcher became ready.

This binary plus its verified runtime sidecar is a local build artifact, not a
GitHub release or deployed product. The crash-forensics executable in
`C:\Users\lonov\webagent-rs\target\release\webagent.exe` was not overwritten.

## Static comparison with the lock-cleanup suspicion

The clean `origin/master` base used by this branch has **no**
`clear_stale_webview_locks` call in
`crates/webagent-transport/src/webview_runtime/runtime.rs`. The crashing
binary, however, reported `webagent 0.12.29 (0880653de+dirty)` and came from
the dirty canonical worktree. That dirty worktree contains an uncommitted
`clear_stale_webview_locks` implementation which unconditionally removes
`profile_dir/EBWebView/SingletonLock` (and the root-level variant) before a
runtime start.

This makes lock cleanup a plausible contributor, not a proven primary cause:

- the affected executable did contain the uncommitted deletion;
- the real Gemini account profile has an `EBWebView` subdirectory;
- no primary panic was persisted, so the exact sequence cannot be reconstructed.

The older local T-1066 line (`feature/T-1066-singletonlock-stale-cleanup`,
`7559c08`, local `master` `e49b4b6`) is diverged from `origin/master` and its
cleanup assumes lock entries directly in the supplied profile directory. It is
not imported here. The clean branch therefore does not execute the unchecked
`EBWebView/SingletonLock` deletion. A future lock-repair task must be designed
against the real `EBWebView` path and must preserve active profiles.

## Controlled `teamleiter` smoke — 2026-12-14

The user explicitly approved a controlled smoke of the isolated local release
artifact. The first harness attempt started launcher PID `15276`, but the
OpenCode server restart interrupted the harness before an agent request was
accepted. Inspection found no `teamleiter` transcript mutation and no surviving
isolated release process. No second smoke was started until that state had
been classified.

The hardened retry harness exposed two non-panic startup/transport issues
before the accepted request:

1. the isolated target had lost `WebView2Loader.dll`, so a direct launch
   exited before Rust `main` with `0xC0000135`; restoring the exact
   `webview2-com-sys 0.33.0` x64 sidecar fixed startup; and
2. `HttpClient` segmented the HTTP headers and body. Because
   `handle_connection` currently performs one socket read, the launcher parsed
   an empty JSON body and returned HTTP 502. A raw single-write probe with an
   intentionally unknown agent returned `Agent nicht gefunden`, proving that
   the body parser—not `teamleiter`—had rejected the segmented request.

The accepted request therefore used one raw TCP write for the complete HTTP
request. This is a **product finding**, not a claim that the default client is
unaffected: the launcher should honor `Content-Length` and read the complete
body. That source fix is not part of this panic-hook branch.

### Accepted run and result

- run directory:
  `C:\Users\lonov\AppData\Local\Temp\opencode\teamleiter-smoke-v2-20261214-172420`
- request window: `2026-12-14T16:24:21.9166634Z` through
  `2026-12-14T16:25:06.4901035Z`
- verified EXE SHA-256:
  `712b5245326512617cff34f80b5f8ddfce0e3fd919b22077083118b87198e450`
- verified loader SHA-256:
  `465a7ddfb3a0da4c3965daf2ad6ac7548513f42329b58aebc337311c10ea0a6f`
- `RUST_BACKTRACE=1` was set for the launcher process
- `/api/agents` returned HTTP 200 and identified `teamleiter` as the primary
  `orchestrator` on its configured `gemini` brain
- one raw request of 314 bytes returned HTTP 200 with the exact reply
  `PONG teamleiter smoke ok`
- `tools_used` and `delegations` were both empty
- the response artifact SHA-256 is
  `6beaae726b6f4cba60cf177059955df239e112cc923a838513ac3364e8db47af`

The authoritative `teamleiter.chat.jsonl` grew from `172,674` bytes / SHA-256
`624befeabbe95755b4d66a21f7b8bb87571b2147a70da155376768378fab2175`
to `172,892` bytes / SHA-256
`ae88838d937776922ab6c57d49c5014769746e6a7b0d10d33a945b95196a6fd7`.
Its two new entries are the smoke request and the exact PONG reply.

The launcher session artifacts are:

- `20261214-172421-launcher-15748.log`, SHA-256
  `dc25cdb2843538f2ee1c0efa4e5aa4eb75aeb7dbfbe3a125bd1a0e46e208f057`
- `20261214-172421-launcher-15748.jsonl`, SHA-256
  `38d19ca7d1ecdb3e7834ba1341832542c0a6a31085df3e7321dd09c880f4c110`

The session log contains `launcher_agent_message` for
`teamleiter`/`gemini`/`orchestrator` and contains no panic or backtrace
marker. Redirected stderr (951 bytes, SHA-256
`b84173233b43a24cc6b2726684669e83e9f0aa45e9e908df2a9bbf8576057d5a`)
also contains no panic or backtrace marker.

### Cleanup

The launcher was still alive when cleanup began. `taskkill /T /F` returned 0.
The independent guardian captured nine unique process IDs (the launcher and
its WebView descendants); after cleanup there were **zero** survivors and
**zero** processes using the isolated release EXE. The unrelated API bridge
from `C:\Users\lonov\Desktop\spielewiese\webagent.exe` (PID `7056`) was
preserved.

After response and cleanup, the PowerShell controller hung while serializing
its final summary. The supervisor first inspected the process state, then
terminated only that already-completed controller PID. The guardian log proves
zero survivors. This harness defect did not change the accepted response or
cleanup result.

The consolidated machine-readable evidence is
`C:\Users\lonov\AppData\Local\Temp\opencode\teamleiter-smoke-v2-20261214-172420\final-evidence.json`
(SHA-256
`393b40c254d511cfc5063395241676f0283b2d23d3f74d10f1d661393597e495`).

### Independent read-only review

The committed smoke evidence was reviewed in a separate detached worktree at
`bc1c781d0262ce518e7fa9dacf017bebd6b5b260`. The final managed reviewer was a
Gemini WebAgent run (`run_id` `20261214_191031_e91e2ed0`), not OpenCode. It
executed the read-only audit script whose byte-identical repository copy is
`docs/proofs/supervisor/smoke-review-history/smoke-review-audit.ps1` (SHA-256
`a13c697876dd422a652f44633e3757da51f6f9f6a2dcb589a9813ec78945c2c1`),
inspected the committed Git objects and proof, recomputed the current artifact,
session, transcript and evidence hashes, and checked cleanup and process state.
Its first `pwsh` invocation failed because `pwsh` is not installed; the reviewer
corrected itself to `powershell.exe` and completed the audit. The run finished
with status `done`, seven cycles, four action steps, zero file writes and zero
file-action attempts. The detached review worktree remained clean.

The final verdict was:

> Smoke proof bc1c781 accurately records the controlled teamleiter smoke
> (`HTTP 200`, reply `PONG teamleiter smoke ok`, no tools/delegations, no
> panic/backtrace markers, verified artifact/transcript/session hashes, and 0
> process survivors after cleanup), and a new clean worktree from
> `origin/master` is authorized for the SDLC run even while F-2 (launcher
> single-read socket/body limitation) and the unknown primary panic remain
> open.
>
> `VERDICT: ACCEPTED` — The smoke proof accurately reflects the observed
> controlled smoke run and permits starting a clean `origin/master` SDLC
> worktree while F-2 and the unknown primary panic remain documented as open.

The review artifacts are:

- run metadata: SHA-256
  `a2689cc0ac8ba0dac4a3a50e1074f7501d2b6aa0a7dfe8945bebb0bfe81979b9`
- run transcript: SHA-256
  `46cd97db28ce3ae21dc7d58fa1604a7b50af94bfab3e4550931c9cd7fd10c099`
- session log: SHA-256
  `dc0a74e81fdb770072addcf8cfa242875878b6bd04fc96c705674df2ea6222d6`
- session JSONL: SHA-256
  `9a4e3eca8a76e38ad5a1a44928fb1cb35ce4ee83bd6c5634149ad803cd6d9e2e`
- source consolidated review evidence: SHA-256
  `d57af4ea0a497b062c01fa5ba89d22f46c2a1089b06b25f5e25b83224fd42d98`
- durable machine-readable review evidence:
  `docs/proofs/supervisor/smoke-review-evidence-20261214.json`, SHA-256
  `9c5ea9458cf5d47cadd7c5a3b984af86f6bcfb4348ce9edc244f84a138719800`
- durable review history:
  `docs/proofs/supervisor/smoke-review-history/`; Gemini plain-chat verdict
  SHA-256 `1596a8ac4b76fe5b23cc07dcab6f56172668cf6c339f641c8dafa10875541d64`,
  ChatGPT plain-chat rejection SHA-256
  `cd4973afc0bd1137b12043a644384b3f45df5be0f3eee16c78d40dddeaec5bf2`,
  Gemini managed audit log SHA-256
  `706020f8957182728c9edad2da15472da4e63fdc1d5735c2450d839d63233f8a`

An earlier plain-chat ChatGPT review rejected the package because that review
transport could not inspect the original files and treated authorization to
start the next SDLC stage as proof that the full SDLC had already completed.
Its actionable requests were checked rather than accepted blindly: the
accepted managed reviewer recomputed the hashes and inspected Git, cleanup,
transcript and process state directly. That ChatGPT response is review history,
not the acceptance verdict.

Two residual evidence limits remain explicit: the pre-smoke transcript bytes
were not retained separately, and a complete raw HTTP wire capture was not
retained. The recorded before hash, exact 218-byte delta and current tail
corroborate the transcript mutation; the response artifact, session log and
controller status corroborate HTTP 200. Neither limitation is presented as
stronger evidence than it is.

## Result and next step

The approved controlled smoke **passed**: `teamleiter` accepted the request,
returned the exact PONG response, used no tools, delegated to no worker, and
left no process behind. No panic was reproduced, so the original panic at
`23:12:58` remains unknown because the old hook did not persist it and no
matching dump was available.

The smoke evidence was committed and independently reviewed with an
`ACCEPTED` verdict. The dogfooding goal may now be handed to `teamleiter` on a
**new clean worktree from `origin/master`**. The launcher HTTP body-read
finding remains open and must not be presented as fixed by this proof.

No push, merge, tag, release, or deployment is authorized by this proof.
