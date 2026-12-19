> **Referenz** — Beleg für T-1064 (G-003: lokaler Host und kleinster prüfbarer Testschritt).

# T-1064 proof: local host and smallest verifiable code slice

- Date: 2026-12-18
- Owner: local/opencode
- Branch: `docs/T-1064-host-proof`
- Base: `master` at `877137fbf8cf13aab850f2622083daae64571eed`
- Claim: `docs/TASKBOARD.json` T-1064 `claimed`, `claimed_at=2026-12-18T23:58:36+01:00`.

## Host

- Hostname: `LENOVOSIRIS`
- User: `lonov`
- OS: `Microsoft Windows 11 Pro`, `AMD64`
- Git: `git version 2.56.0.windows.4`
- Default toolchain: `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`
- Installed toolchains: `stable-x86_64-pc-windows-gnu`, `stable-x86_64-pc-windows-msvc (active, default)`
- `gcc`/`dlltool` are not on PATH; the GNU toolchain is usable only for crates that do not need those tools. The default MSVC toolchain lacks `link.exe`.

## Commands and exit codes

Host inventory:
- `rustc --version` → `rustc 1.100.0 (0ef1bc386 2026-11-09)`, exit 0
- `cargo --version` → `cargo 1.100.0 (3acc79c0c 2026-11-05)`, exit 0
- `rustup toolchain list` → GNU + MSVC stable, exit 0
- `where.exe gcc` → not found, exit 1

Focused test after adding two assertions to the existing `store_dateiname_ist_brainsicher` test:
`cargo +stable-x86_64-pc-windows-gnu test -p webagent-core --lib provider_sessions::tests::store_dateiname_ist_brainsicher -- --nocapture`

Result:
- `running 1 test`
- `test provider_sessions::tests::store_dateiname_ist_brainsicher ... ok`
- `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 740 filtered out`
- exit 0

## Change

Only `crates/webagent-core/src/provider_sessions.rs` was changed in code: two additional assertions for whitespace trimming and separator sanitization in the existing test. No new module, store, CLI flag or mechanism was introduced.

## Boundary

G-003 is not done. No full SDLC run, live provider test, login, tag, release or deployment was performed. The MSVC linker gap and missing GNU C tools remain documented limitations.
