# How a mission is run

Settled by DEC-0052 (accepted by the owner on 2026-11-26). Two roles, two lanes.

The lane comes from the mission's `risk`, unless its front matter sets `lane`.

| | `light` (`T0`, `T1`) | `full` (`T2`) |
| --- | --- | --- |
| For | docs, ordinary code, nothing that writes into users' repositories, no security rule | security, release, schema-breaking, anything that writes into a repository from a remote source |
| Coder | one session, tests first | one session, tests first |
| Reviewer | one fresh session, one pass | a fresh session per round, up to 3 rounds |
| Reviewer's own work | cites the CI run for fmt, clippy and the tests (below), runs the mission's new tests by name, reads the check behind every milestone line, one targeted attempt to break the riskiest invariant | all of that, plus attacks from a scratch crate outside the repository, new checks replayed on the old code |
| Blocking findings | the coder session is resumed with them, once; a new review only if the fix goes beyond the findings | a fix round by the same coder, then a fresh reviewer |
| Non-blocking findings | the notebook | the notebook |

The reviewer is never the coder, and never edits code or tests. That does not change between lanes.

## The pull request and the CI (MIS-0037)

- The pull request is opened as a draft as soon as the first commit (the tests) is pushed: by the coder, or by the orchestrator when the coder cannot. It is marked ready when the mission's status is `review`.
- The coder iterates with targeted commands, for the crates touched and those that depend on them: `cargo check -p <crate>`, `cargo nextest run -p <crate>` (or `cargo test -p <crate>`). The full suite runs once, at the end, before `review`: `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`. The coder does not wait for CI to set `review`.
- The orchestrator launches the reviewer as soon as the status is `review`, beside the CI, not after it.
- The reviewer does not run `fmt`, `clippy` or the full suite again when the Linux `check` job of a full `ci` run is green on the reviewed sha, or when the run on that sha is reduced and its `scope` job cites a green full run: the review cites the run id and the sha. If that job is red, the review reports its failure (blocking when it makes a milestone line false); if it has not finished when the review is otherwise written, the reviewer waits for it. The reviewer still runs the mission's new tests by name, the attacks from outside the repository, and in the `full` lane the new checks replayed on the old code: none of that changes, and the `full` lane is otherwise unchanged.
- A CI failure after the review started (a macOS or Windows job, `tools-real`) goes back to the coder session, which is still open. A new review only if the fix goes beyond that failure, as for a blocking finding of the `light` lane.
- What `ci` runs: `scope` on every run, then one `check` job on Linux (GitHub-hosted ubuntu-24.04) unless `scope` proves that the commit differs from a commit already tested in full only in `work/`, `design/` or `research/` (the run is then `reduced` and `check` is skipped). `check` runs fmt, clippy, the tests, `codebase check` and `codebase check --strict --delegates` with gitleaks. The `gate` and `observe` workflows were removed (owner decision, 2026-12). `nightly.yml` (daily, only when the default branch changed) does the full rebuild, the ignored tests, `cargo deny check` and `cargo xtask lint-selftest`; `tools-real.yml` runs the real Node and Bun downloads. A secret pasted in a report or review is only caught by the nightly gitleaks run, so reviewers and coders run `codebase check --strict --delegates` themselves before handing back.
- The merge rule: the verdict is `valid`; `check` is green on the head, or the head's run is reduced and its `scope` cites that green full run; the orchestrator also runs the full gate itself (the owner no longer relies on CI alone). The orchestrator waits for nothing more on a commit that changes only `work/`, `design/` or `research/`.

## Where things go

- Prompts: `work/prompts/` (`coder.md`, `reviewer-light.md`, `reviewer-full.md`). A launch says which prompt, which mission and which commit, nothing else.
- Per mission: `work/runs/MIS-nnnn/` holds `report.md` (coder), `review.md`, `review-2.md`... (reviewer) and `fix-round-1.md`... (coder). The mission file itself only gets its `status` and its Log.
- Notebook: `work/notebook/NB-nnnn-<slug>.md`, one trap per file, written from the reviews' "Notebook candidates", never deleted.
- Measure: `work/flow-log.md`, one row per mission.

## What the orchestrator does, and no more

- Starts the next mission: the first one with `status = "ready"` whose `depends_on` are all `done`. Independent ready missions may run in parallel, one branch each.
- One bookkeeping pull request per mission: the statuses, the notebook notes, the flow-log row and the next mission's `ready` travel together in it.
- A coder session stays open until the verdict, so a fix resumes it with its context instead of starting from scratch.
- Reviews are read for the verdict and the blocking findings; the rest goes to the notebook as it is.
- A notification that needs no action gets one line.

## Measure

`work/flow-log.md` records, for every mission, the lane, the sessions used, the minutes from launch to merge, the blocking findings the review found, and the rounds. A lighter lane stays only if it finds as many blocking findings as the full one would have, on work of the same kind.
