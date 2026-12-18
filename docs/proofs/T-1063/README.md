> **Referenz** — Beleg für T-1063 (G-003 Einstieg, kleinster lokal belegbarer Slice).

# T-1063 proof: smallest locally verifiable G-003 step

- Date: 2026-12-18
- Owner: local/opencode
- Branch: docs/T-1063-g003-entry-proof
- Base: 99076ba (master at clone time)
- Host: LENOVOSIRIS, Windows 11 Pro, AMD64
- Toolchain: rustc 1.100.0 (0ef1bc386 2026-11-09), cargo 1.100.0 (3acc79c0c 2026-11-05), git 2.56.0.windows.4

## Claim
T-1063 was `free` in docs/TASKBOARD.json before this work. It is now claimed by `local/opencode` on branch `docs/T-1063-g003-entry-proof` with `claimed_at=2026-12-18T22:47:42+01:00`.

## What was verified
The smallest G-003-relevant slice verifiable on this host is the durable provider-session store that backs launcher-agent conversation continuity (`crates/webagent-core/src/provider_sessions.rs`), which is a prerequisite mechanism for the standard launcher pipeline used by G-003.

Command:
`cargo +stable-x86_64-pc-windows-gnu test -p webagent-core --lib provider_sessions::tests::store_roundtrip_und_fehlende_datei -- --nocapture`

Result:
`running 1 test`
`test provider_sessions::tests::store_roundtrip_und_fehlende_datei ... ok`
`test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 741 filtered out`
Exit code: 0

## Negative / limitation evidence (truthfulness)
Command `cargo test -p webagent-core --lib ...` with the default MSVC toolchain failed before running tests because `link.exe` was not found (Visual Studio C++ Build Tools missing on this host); exit code 1.

Command `cargo +stable-x86_64-pc-windows-gnu test -p webagent-webui --lib orchestrator_prompt_enforces_review_before_ship -- --nocapture` failed during dependency compilation because `gcc.exe`/`dlltool.exe` were not found for `windows-sys`; exit code 101. Therefore this proof does **not** claim the full webui/orchestrator gate was green on this host.

## Publication
The local work branch was committed as `26354bc` (author/committer `opencode <opencode@webagent.local>`) and pushed to `origin/docs/T-1063-g003-entry-proof`; exit code 0, remote confirmed `[new branch]`. No force-push, no history rewrite. Per AGENTS.md section 5 the work-branch push is part of the finished slice and does not need separate approval.

## Pull request
Opened PR #242 (`https://github.com/st0rax/webagent-rs/pull/242`) from this branch to `master`; `gh pr list --head docs/T-1063-g003-entry-proof --state open` returned `number: 242, state: OPEN, baseRefName: master`. Merge, tag, release and deployment remain with the integrator.

## Boundary
This is only the smallest locally verifiable G-003 step. It does not claim a completed SDLC run, does not claim G-003 done, performs no live provider test, no login, no merge, no tag, no release, and no deployment. PR #242 is open, not merged.

## Verification commands for the documentation slice
- `git diff --check` (exit 0)
- JSON parse of `docs/TASKBOARD.json` and `docs/CURRENT_WORK.json` succeeded after edits (`python -c "import json; ..."`, both OK).
