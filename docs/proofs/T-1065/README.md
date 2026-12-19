> **Referenz** — Verifikationsbericht für T-1065 (Einstieg ohne Chat-Briefing).

# T-1065 verification report: README-only onboarding check

- Date: 2026-12-19
- Owner: local/opencode
- Branch: `docs/T-1065-readme-verification`
- Base: `master` at `14e1e8973e80792df5602413488e61bcc607e09f`
- Claim: `docs/TASKBOARD.json` T-1065 `claimed`, `claimed_at=2026-12-19T00:09:10+01:00`.
- Host: `LENOVOSIRIS`, `lonov`, Microsoft Windows 11 Pro, AMD64, git 2.56.0.windows.4, rustc 1.100.0 (0ef1bc386 2026-11-09).

## Method

Read the README ("Sent here to contribute?", "Quick start", "Platforms and release binaries") plus the linked entry documents in the README's stated order (`AGENTS.md`, `START_HERE.md`, `GOALS.md`, `docs/WORK_CONTRACT.md`, `docs/CURRENT_WORK.md` section `## Jetzt`, `docs/TASKBOARD.json`, `docs/GIT_GLOSSAR.md`). No chat briefing, no maintainer request, no Issue number was used. Per the task DoD, findings are described here and were **not** silently fixed.

## Result: confirmation

The README alone was sufficient for the three questions of this task:

1. **Product definition (G-003):** stated explicitly — "Until further notice, the finished product is G-003 in `GOALS.md`"; a green build or an empty-looking board is not that product.
2. **Task claiming:** fully specified — open `docs/TASKBOARD.json`, claim exactly one `"status": "free"` cell (`owner`, `branch`, `claimed_at`), JSON is the source of truth, `docs/TASKBOARD.md` is only a mirror, do not claim cells with an `owner`, parallel contributors claim different cells on isolated branches.
3. **Host for which build:** the "Platforms and release binaries" table names the three shipped targets (Windows x86_64, Linux x86_64, Android aarch64) and the WebView backends (WebView2 on Windows, WebKitGTK on Linux; `libwebkit2gtk-4.1-0` requirement).

## Findings (gaps, not fixed)

1. **Stale free-cell list in README and START_HERE.md.** Both name "T-1063, T-1064, T-1065" as the free cells. After this task's predecessors were merged, T-1063/T-1064 are `done` and T-1065 is `claimed` here. The documents do self-correct (they also say to consult `docs/TASKBOARD.json` as the source of truth), but the hard-coded list becomes misleading for the next contributor within hours. Suggested follow-up: replace the list with a pointer to the board, or update it in the same wave that claims a cell.
2. **Developer-host guidance is not in the README.** The README covers use (release download, WebView2/WebKitGTK runtime) but not the build-side host matrix: a Windows contributor without Visual Studio C++ Build Tools gets `link.exe not found` on the default MSVC toolchain; the GNU toolchain additionally needs `gcc`/`dlltool` on PATH for crates that build C dependencies. This bit the actual contributor host for T-1063/T-1064 (documented there as negative evidence). Suggested follow-up: a short "build host prerequisites" section or pointer from the README/START_HERE to `webagent_linux_dev.md` and the CI workflow matrix.
3. **No explicit claim-timestamp format in README.** `claimed_at` is exemplified only in `docs/CURRENT_WORK.md` (`2026-12-18T22:47:42+01:00`). Minor; the board shows prior values.

## Boundary

G-003 is not done. No entry text was rewritten (explicit non-goal of T-1065). No live provider test, login, tag, release or deployment. Merge/tag/release/deploy remain with the integrator.
