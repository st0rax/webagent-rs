# T-1045 proof: CLI run-group vs leaf conflict (Phase 19)

> **Referenz.** Docs-only design. No clap / Rust changes.

**Claim.** Branch `docs/T-1045-run-group-design`, owner `grok-agent`,
2026-12-06. Depends on T-1038.

## Delivered

- Extended `docs/arch/CLI_GROUPS.md` with **§9**:
  - conflict explanation (`run` leaf vs parent)
  - options matrix A–E
  - recommendation: never name a parent `run`; optional nest as `jobs`;
    status quo accepted; follow-up deferred (sketch F-jobs, not on board)
  - `ensure-bridge.ps1` / `api serve` compatibility note
- Touched `docs/arch/STRUCTURE_BAZAAR.md` pointer to the decision.
- Board claim mirrored.

## Non-goals

- No clap attribute / command rename in this PR.
- No hard-remove of alias names.
- No claiming of F-jobs / no new TASKBOARD IDs for the nest.

## Checks

- `git diff --check`
- CLI_GROUPS §9 names the decision and compatibility invariant.

## Merge

- PR **#153** merged as 6f13e26 on 2026-12-06; CI green. Board status done.
