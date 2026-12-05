# MIS-0068 report

## What was built

- L1. `codebase status` calls `check::evaluate` in its own process. The diagnostics that the loaders print go through `workspace::say`, which keeps them while `workspace::captured` runs; the first line of the first one is the reason of an `error` report, as before, but read from memory, not from a child's standard error. The status goldens did not change. A task blocked through skipped steps now says `needs step fmt, which failed` with the failure at the root of the chain (`root_step` in `codebase-run/src/text.rs`), not `needs step lint, which was skipped`.
- L2. `action.yml`: the `sha256` input is checked before the downloads, the save step needs `steps.install.outcome == 'success'`, the `run` input is one line with at least one target, and the snippet of `docs/ci.md` has `id: setup`.
- L3. Job `action-remote` of `ci.yml` uses `forgeron-sh/codebase@2de981a5ccf0ed7edd678151e63d454492f00f09 # v0.2.0` (the commit of the tag: every action of the file is pinned by a commit), with `version: v0.2.0`, `report: "false"` and `contents: read`. It checks the binary, the version and `CODEBASE_HOME`.
- L4. The `release.yml` checker strips quotes and backslashes from the words of `test`, `[` and `printf`, and refuses `${!`, `$[` and an offset that is not digits. `work/prompts/contract.md` was not edited: its `touches` list is a template line the contract itself fills (N-review-3 stays a note).

## Milestones and checks

| Line | Check |
| --- | --- |
| L1 | `cargo test -p codebase --test status` (12 passed), `cargo test -p codebase-run --lib` |
| L2 | `cargo test -p xtask --test action` (25 passed, one new: `a_malformed_sha256_input_is_refused_before_any_download`) |
| L3 | the same file, `the_remote_action_job_uses_the_released_action_by_its_tag_commit`; the job itself runs in the gate |
| L4 | `cargo test -p xtask --test release_workflow` (20 passed, eight new bypasses in `NB_0113_BYPASSES`) |

## Not done

- NB-0116 (MIS-0067) N1: a miss that ran still lists the files again. Skipping it is only safe if the files a task wrote are known; a run does not know them. Left to a decision.
- NB-0103 N6 to N9 and NB-0118 N4 to N8: outside the contract, still open in their notes.
- The `run` input check of the Action is shown by hand on the three cases (one target, two lines, blanks), not by an automated test: the step runs in the gate through `action`.
