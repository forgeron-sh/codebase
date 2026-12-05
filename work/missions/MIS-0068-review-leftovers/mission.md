+++
id = "MIS-0068"
title = "Review leftovers: `status` evaluates the check in process, a blocked task names the failed step, the Action is tighter and tested from a release, the release checker refuses its known bypasses"
initiative = "INI-0012"
status = "done"
depends_on = []
decided = ["DEC-0057", "DEC-0065"]
touches = ["crates/codebase/src/status.rs", "crates/codebase/src/check.rs", "crates/codebase/src/workspace.rs", "crates/codebase/tests/status.rs", "crates/codebase-run/src/text.rs", "action.yml", ".github/workflows/ci.yml", "xtask/tests/action.rs", "xtask/tests/release_workflow.rs", "docs/ci.md", "docs/status.md", "work/prompts/contract.md", "work/notebook/", "work/runs/MIS-0068/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

Close the small leftovers of the latest reviews: NB-0118 N3 (`codebase status` runs `codebase check` in process), NB-0119 N1 (the summary line of a task blocked through skipped steps names the failed step), NB-0116 (MIS-0062) N4, N6, N7, N8 (the Action), NB-0117 N-review-1, N-review-2, N-review-3 (the release checker, the contract template), and a CI job that uses the Action from a release, as another repository does.

## Why

The owner asked on 2026-12-05 to settle what the last reviews left. Each point is small and has a note behind it.

## Constraints

- The check in `status` is the same evaluation as `codebase check` (same rules, waivers, clock, no delegates, no strict); what the evaluation would say on standard error is kept and gives the one-line reason of an `error` report. Every golden of `tests/expect/status/` is unchanged.
- The job that uses the Action by `forgeron-sh/codebase@<commit of v0.2.0>` needs `contents: read` only and posts no check run.
- No decision, schema or other mission contract is changed.

## Out of scope

NB-0116 (MIS-0067) N1, the listing made again after a miss that ran (it needs the files a task wrote, which `--observe` knows and a run does not: a decision on the cost against the safety of the key); NB-0103 N6 to N9 (the posting is in `crates/`, the generated workflow in `layers/`); NB-0118 N4 to N8; NB-0116 (MIS-0062) N1 to N3 and N5.

## Context

NB-0116 (MIS-0062), NB-0116 (MIS-0067), NB-0117, NB-0118, NB-0119; `docs/ci.md` ("The Action"); `xtask/tests/action.rs`, `release_workflow.rs`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| L1 | `status` runs the check in process; a blocked task names the failed step | `cargo test -p codebase --test status` (goldens unchanged, nothing on standard error); `cargo test -p codebase-run --lib` (`a_step_blocked_through_skipped_steps_names_the_failure_behind_it`) |
| L2 | The Action checks `sha256` before any download, saves nothing after a failed install, wants one line of targets with at least one; the docs snippet has its `id` | `cargo test -p xtask --test action` |
| L3 | The Action is used from a release | job `action-remote` of `ci.yml` (the gate), `the_remote_action_job_uses_the_released_action_by_its_tag_commit` |
| L4 | The release checker refuses quoted operators, `${!`, `$[`, non-numeric offsets; the contract template lists the flow-log and initiatives | `cargo test -p xtask --test release_workflow` |

## Stop when

- The in-process check changes a status golden: stop, record which.

## Log

- 2026-12-05: done in one session. See `work/runs/MIS-0068/report.md`.
