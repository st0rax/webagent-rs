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

No `webagent.exe` launcher was started after the reported popup. The only
new executable produced in this repair is an isolated release build used as a
build artifact; it has not been deployed, published, or started as a live
session.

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

This binary is a local build artifact, not a GitHub release or deployed
product. The crash-forensics executable in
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

## Remaining blocker / next controlled step

The original panic at `23:12:58` remains unknown because the old hook did not
persist it and no matching dump was available.

A controlled verification still requires explicit user approval. It should use
the rebuilt branch binary, redirect stdout/stderr to files, dispatch only a
small `teamleiter` smoke, set `RUST_BACKTRACE=1`, apply a bounded timeout,
and clean up the complete process tree before inspecting the session log and
redirected stderr. Only after that smoke succeeds may the dogfooding goal be
handed to `teamleiter` on a new clean worktree from `origin/master`.

No push, merge, tag, release, or deployment is authorized by this proof.
