# How a mission is run

Settled by DEC-0065 (the owner, 2026-12-05), which supersedes DEC-0052. Speed first: one thread per mission, one review, one targeted fix round, the full gate once, in CI. There are no lanes: `risk` says what a mission touches, it does not change the flow.

## One thread, one mission

- The coordinator (the project chat) starts one thread per mission and reads its result. It does not run missions itself.
- In the thread, one `coder` session carries the mission from the contract to the pull request, and stays open until the merge so that a fix resumes it with its context.
- The `coder` and the `reviewer` run on Sonnet (`claude-sonnet-5-5`), to save tokens (owner, 2026-12-05). A mission whose coder is blocked twice, or whose review finds the same class of defect twice, goes back to the owner, who may name a stronger model for it.
- One fresh `reviewer` session checks the result. The reviewer is never the coder, never edits code or tests, and writes only `work/runs/MIS-nnnn/review.md`.
- The thread merges when the verdict is `valid` and the gate is green, then does the mission's bookkeeping (below) and stops.

## Before `ready`: the contract lint

A contract is set `ready` only after the checklist of `work/prompts/contract.md` passes: every path a milestone needs is in `touches`, every command a check names exists, every check runs before merge or is marked as a post-merge step, the mission fits one coder session. Most blocked missions so far were contract defects (a missing `touches` path, a command that does not exist, a check only a merge can run); the lint is there to catch them before a session is spent.

## The coder

- Tests first, then code, one commit per milestone (`work/prompts/coder.md`).
- Iterates with targeted commands only: `cargo check -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`, the tests of the crates it touches and of those that depend on them. Before `review`: `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` (fast, no tests). The workspace tests are never run locally: they are the gate's.
- Old-code replay only for a check that guards a fix (not a new feature's checks): one scratch worktree per mission, built once with its own target directory (or `sccache` when installed), and only those tests run there.
- Opens the draft pull request at the first push, sets `review` and marks it ready when the milestones pass, without waiting for CI.

## The reviewer

- Starts as soon as the status is `review`, beside the CI.
- Cites the CI for fmt, clippy and the workspace tests (the Linux `check` job of a full `ci` run on the reviewed sha, or a reduced run whose `scope` cites a green full run). Never runs them again. If `check` is red, that is the first finding.
- Runs the mission's new tests by name, reads the check behind every milestone line, and makes one targeted attempt, outside the repository, to break the riskiest invariant of the mission (for a mission that writes into a user's repository: a path that escapes the root, a link, a re-run on its own result).
- Replays on the old code only the checks that guard a fix, in one worktree built once.
- One pass. Blocking findings only when a milestone line is false or a rule of `AGENTS.md` is broken; everything else is a notebook candidate.

## One fix round

- Blocking findings go back to the same coder session, once: checks first, then the fix, `work/runs/MIS-nnnn/fix-round-1.md`.
- The fix is checked against the blocking findings and the diff of the fix only (the same reviewer session if it is still open, else a fresh one with that narrow scope), in `review-2.md`. Not a new full review.
- A second fix round only if that check finds the fix itself wrong. After it, the mission is `blocked` and the owner decides.
- A CI failure after the review started goes back to the coder the same way; a new check only if the fix goes beyond that failure.

## The gate, once

- The gate is the `ci` workflow on the pull request's head: `scope`, then the Linux `check` job (fmt, clippy, the workspace tests, `codebase check`, `codebase check --strict --delegates` with gitleaks), unless `scope` proves the commit differs from a fully tested one only in `work/`, `design/` or `research/` (a reduced run).
- Nobody runs the full suite outside it: not the coder, not the reviewer, not the thread at merge.
- `nightly.yml` (daily, when the default branch changed) does the full rebuild, the ignored tests, `cargo deny check` and `cargo xtask lint-selftest`; `tools-real.yml` the real Node and Bun downloads; `corpus.yml` (weekly) the differential corpus.
- The merge rule: verdict `valid`, and `check` green on the head or the head's run reduced with its `scope` citing a green full run.

## Where things go

- Prompts: `work/prompts/` (`contract.md`, `coder.md`, `reviewer.md`). A launch says which prompt, which mission and which commit, nothing else.
- Per mission: `work/runs/MIS-nnnn/` holds `report.md` (coder), `review.md` and `review-2.md` (reviewer), `fix-round-1.md` (coder). The mission file itself only gets its `status` and its Log.
- Notebook: `work/notebook/NB-nnnn-<slug>.md`, one file per mission's leftovers, written from the review's "Notebook candidates", never deleted.
- Measure: `work/flow-log.md`, one row per mission.

## Bookkeeping, in the mission's own pull request

The mission's status, its notebook note, its flow-log row, the initiative's Log (and its status when its last mission is done), and the next mission's `ready` travel in the mission's pull request, before the merge. Nothing is left for a later bookkeeping pull request.

## Measure

`work/flow-log.md` records, for every mission, the sessions used, the minutes from launch to merge, the blocking findings and the fix rounds. If a defect that a second review round would have caught reaches `main`, the notebook records it and DEC-0065 is revisited.
