# T-1044 proof: root crate split design (Phase 19)

> **Referenz.** Docs-only design for further business crates after
> core/transport/api. No Rust moves.

**Claim.** Branch `docs/T-1044-root-crate-split`, owner `grok-agent`,
2026-12-06. Depends on T-1038.

## Delivered

- Extended `docs/arch/CRATE_SPLIT.md` with **§10 Phase 19**:
  - module → crate table (`controller`, `benchmark`, `tui`, `webui`)
  - allowed dependency direction
  - migration order + risks
  - sketched follow-ups F1–F4 (not claimed / not added to TASKBOARD)
- Touched `docs/arch/STRUCTURE_BAZAAR.md` pointer to T-1044/T-1045.
- Board claim mirrored.

## Non-goals

- No Cargo workspace change.
- No layer-exception mass delete.
- No claiming of extraction follow-ups.

## Checks

- `git diff --check`
- Document aligned with live workspace members: `webagent`, `webagent-core`,
  `webagent-transport`, `webagent-api`.

## Merge

- PR **#151** merged as `9de9b28` on 2026-12-06; CI green. Board status `done`.
