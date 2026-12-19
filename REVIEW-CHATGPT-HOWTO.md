# Independent READ-ONLY review against ChatGPT — how we do it

**Referenz:** Unabhängiges READ-ONLY-Review-Verfahren für jede Ship-Welle; nicht nachreichbar, an der Quelle pflegen.

This is the procedure used for every ship wave in this repository (currently
`feat/relay-conversation-resume`). It is written for the Linux/Alpine side so
that the same standard is applied there.

It is written for an **agent**. No secrets belong in this file.

---

## 0. What the review is

- An **external, independent READ-ONLY review** performed by a ChatGPT
  conversation that is *not* the implementing agent.
- **Independence is a hard precondition, not a formality.** The reviewing
  conversation must never be the conversation (or agent) that wrote the code
  under review — that would be a **self-review** and is **not admissible**,
  no matter how good the review looks or how much time it would save.
  - If the implementation was written by a ChatGPT conversation (for example
    the "linux coder" session that produced the Alpine/Linux changes), then the
    review of those changes must run in a **different** conversation that never
    authored that code.
  - If the implementation was written by an agent outside ChatGPT (for example
    the Codex/OpenCode session that produced the `relay --conversation-url`
    feature), a ChatGPT conversation that only reviewed the diff is a valid
    independent reviewer — even if the same account is used elsewhere for
    unrelated work.
  - When in doubt: state the relationship explicitly in the review request
    ("the implementation was produced by <other agent/session>; this
    conversation did not author it") so the reviewer can refuse the mandate if
    it turns out to be a self-review.
- The reviewer reads the state **on GitHub** (commit, compare diff, files) and
  answers with a verdict in a fixed, machine-readable format.
- The review is a **hard gate**: no merge, no tag, no release, no deployment
  before `VERDICT: APPROVED`. A rejected review is a normal outcome — it means
  fix, re-gate, re-review.
- The reviewer must not build, test, change files, or touch git. The review
  request says so explicitly.

## 1. Bind the review to exact commits

| Field | Meaning |
|---|---|
| `IMPLEMENTATION_COMMIT` | last commit that contains the **behaviour** under review |
| `FINAL_HEAD` | final head of the wave (implementation + docs), the head that gets published |

Both are full 40-char SHAs and are printed in the request **and** in the
answer. The parser refuses an answer that is bound to a different SHA.

## 2. Build the review request — it must be self-contained

The reviewer may start in a **fresh session with no history**. Therefore the
request file must contain everything:

1. the purpose and the branch/scope ("round 1 for this branch", what is *not*
   in scope),
2. the bindings (section 1) and GitHub links (compare diff, per-commit links,
   the files to read),
3. a numbered checklist — one `FINDING_<n>` per item, each checkable against
   a file/path,
4. the **gate evidence as *submitted* evidence** ("these numbers were produced
   locally, you cannot verify them — do not treat them as verified"),
5. the hard safety rules of the reviewer (no builds, no tests, no provider
   processes, no git mutations, no file writes),
6. the **exact response format** (section 6) including the instruction:
   *"if you do not have sufficient evidence, the finding is `UNRESOLVED` with a
   reason — **not** `RESOLVED`"*,
7. known open blockers, stated honestly, and the explicit question whether the
   new code reproduces them.

Keep it compact (≈10 KB). Long requests get truncated or time out.

## 3. Send it

Build the binary from the **exact reviewed commit** first (the relay needs the
`--conversation-url` / `--resume-last` flags, which are not in `master` yet —
a released `v0.12.30` binary cannot target an existing conversation).

Windows (MinGW toolchain):

```powershell
cargo +stable-x86_64-pc-windows-gnu build --offline --locked
.\target\debug\webagent.exe relay --brain chatgpt --message-file reviewer-message.txt --timeout 1200
```

Linux (the build the CI uses):

```bash
cargo build --release --locked --no-default-features --features tui,webview
./target/release/webagent relay --brain chatgpt --message-file reviewer-message.txt --timeout 1200
```

To continue an **existing** review conversation, add the pinned URL:

```bash
./target/release/webagent relay --brain chatgpt \
  --conversation-url 'https://chatgpt.com/c/<conversation-id>' \
  --message-file reviewer-message.txt --timeout 1200
```

Keep the **raw output unmodified** as evidence (`relay-<name>-response.txt`).

## 4. Turn the answer into an artifact — fail-closed

A small parser turns the raw text into a JSON artifact (verdict, bindings,
severity counts, per-finding status, regression checks, notes, SHA-256 of the
raw file). It must **abort without writing** when:

- the verdict is not `APPROVED`,
- the implementation commit / final HEAD do not match the binding,
- `FILES_CHANGED_BY_REVIEWER` is not `[]`,
- `OPEN_FINDINGS` or `NEW_FINDINGS` is not empty,
- a `FINDING_<n>` is missing, not contiguous, or not `RESOLVED`,
- a regression check is `BROKEN`,
- a mandatory field is missing.

**Never invent, repair or "interpret" a verdict.** A parser that fails closed
is the only thing that makes the gate trustworthy.

## 5. Gotchas observed on 2026-12-17 (read this before debugging)

- **A full conversation disables the send button.** When the reviewer
  conversation has grown too large, ChatGPT offers no enabled send button and
  the relay fails with `ABSENDEKNOPF_DEAKTIVIERT` ("send button disabled,
  although the text is complete in the composer"). This is **not** a code
  defect — start a **new session** for the next review.
- **The relay can return the *previous* answer.** If the page already shows a
  stable assistant message (e.g. from other work in the same conversation),
  the relay returns that text instead of waiting for the new one. Always check
  that the returned text actually contains your verdict block; if not, ask for
  a compact re-emission.
- **Answers can be truncated.** Ask for the verdict block *only*, or request
  the missing part explicitly.
- **The reviewer needs minutes, not seconds.** It reads the diff on GitHub.
  Send **once** and wait. A second send while the first is still generating is
  refused by the UI (same disabled send button).
- **Provider conversation drift.** After sending, ChatGPT may report a
  different conversation id (`https://chatgpt.com/c/local-chatgpt:<uuid>`).
  Keep the pinned URL; use a fresh session for the next independent review.
- **A stale pin is a real bug class.** If the provider legitimately creates a
  new conversation after sending, the persisted session URL must follow it —
  otherwise `--resume-last` keeps pointing at an old conversation. This was
  the P1 finding of the 2026-12-17 review and is exactly what broke the
  dogfooding run (blocker B1).

## 6. Demand this exact answer format

```
VERDICT: APPROVED|REJECTED
REVIEW_SESSION_ID: <session id or "unknown">
REVIEWED_AT: <ISO-8601 UTC>
IMPLEMENTATION_COMMIT: <40-char sha>
FINAL_HEAD: <40-char sha>
FILES_CHANGED_BY_REVIEWER: []
P0: <n>/<n>
P1: <n>/<n>
P2: <n>/<n>
P3: <n>/<n>
DOC_TRUTHFULNESS: <TRUE|FALSE> - <short reason>
FINDING_1: RESOLVED|PARTIAL|UNRESOLVED - <reason with code path>
FINDING_2: ... (contiguous, one per checklist item)
REGRESSION_CHECKS: <one-line summary>
- <check>: HOLDS|BROKEN <code path>
OPEN_FINDINGS:
- <none, or the list>
NEW_FINDINGS:
- <none, or the list>
NOTES: <what was checked, which probes, limits>
```

`OPEN_FINDINGS:` and `NEW_FINDINGS:` are blocks; `none` means empty.

## 7. After `APPROVED`: the publish wave

Order (each step needs its own evidence):

1. code green (tests/clippy/fmt) **and** the review bound to the final HEAD,
2. docs (`docs/CURRENT_WORK.md` + `docs/CURRENT_WORK.json`) **in the same
   wave** as the code — never as a later docs-only PR,
3. merge commit into `master` (assert the reviewed head is an ancestor and
   that the trees are equal),
4. tag on the merge commit (`vX.Y.Z` must match `Cargo.toml` **and**
   `Cargo.lock` — the release workflow verifies this fail-closed),
5. wait for the release workflow, verify the assets,
6. upload the evidence artifacts (gate summary, review raw + artifact,
   acceptance) as release assets,
7. deploy **only from the GitHub release asset**, verify SHA, `state.json`,
   loader and bridge health,
8. preflight, then only now: merge/tag/release/deploy may be claimed — never
   before they actually happened.

The acceptance binds the **final HEAD** and reports *integration pending*; the
taskboard stays `claimed`/`in_progress` until the merge really happened.
