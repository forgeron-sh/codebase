# MIS-0039 report (coder)

Condensed by the orchestrator from the coder's reply (the harness refuses subagents the write of this file). A first coder was killed by a container restart and left an uncommitted tree and a zero-byte `schema/codebase-plan-1.json`; a second coder regenerated the schema, wrote the tests, fixtures, goldens and docs, and reorganised the work into commits by milestone. Nothing was pushed by the coders; CI has not run on this mission. Light lane (T1), no spike.

## Commits (on 462d24b)

| Commit | What |
| --- | --- |
| ed4184e | J1 tests: fixture `tests/fixtures/plan/affected-repo`, 15 goldens `tests/expect/plan/affected-*`, `affected_cli.rs` |
| 3217f70 | J2 tests: shallow clone, CBK-0702/0703, the two options alone; the codes check of `plan_cli.rs` (MIS-0025) now reads two ranges: the only existing test changed |
| c89f60e | J1 and J2 code: `codebase-vcs/history.rs`, `GitSource::at_commit`, `codebase-plan/affected.rs`, `graph::plan` with `Keep`, `crates/codebase/src/affected.rs`, regenerated schema, CBK-0701 to 0704, `crates/codebase-plan/tests/affected.rs` |
| 3b96d80 | J3: property test (2,000 seeded cases) and 30 generated repositories end to end |
| 0dd5eb9, a3f758a | J4: docs check, then `docs/plan.md` "Affected tasks", `docs/run.md`, `docs/cli.md` |
| be8283c | status `review`, Log |

## What was built

The changed paths are the merge-base to HEAD diff (renames off) plus the index, the working tree and untracked files that git does not ignore (all through the `git` subprocess, no `gix`). Seven rules, each chosen to over-select: inputs, no inputs, manifest/lockfile/dependency project, global files, definition diff against the contract at the merge base (read without a checkout), "everything" (layers changed, base contract unreadable), and `needs`. JSON fields are optional additions to `codebase-plan/1`; every existing golden is unchanged. Codes: CBK-0701 shallow clone missing the base (exit 4), 0702 unknown revision (exit 2), 0703 unrelated histories (exit 4), 0704 change unreadable (exit 4).

## Results (Linux, local)

nextest 1217 passed, 9 skipped; clippy, fmt, `cargo deny check`, `lint-selftest`, `shop --check` clean. J1/J2 tests at 3217f70 (before the code): 19 of 21 fail. J3: three mutations (rule 7 removed, `!` exclusions honoured, no-input tasks not affected) are each caught by a named seed. Cost at 10,000 tasks (release): `plan` 0.25 to 0.35 s, `plan --affected` 0.66 to 0.80 s.

## Deviations and open points

- Code written before its tests (by the first coder); J1 and J2 share one code commit; a J1 test lives in the code commit because it needs the new API.
- The binary is built without clap's `help` feature, so `--help` shows nothing for any command: the J4 line about `--help` is met in `main.rs` only. Notebook candidate.
- A release build warns of an unused variable at `crates/codebase/src/tool_common.rs:418`, not this mission's code.
- Not verified: CI on any system.
