# MIS-0058 review, round 2 (reviewer, check of fix round 1)

Scope: B1 and B2 of `review.md`, and the fix diff `77570e3..8b57b76` (`0243d82`, `51e9619`, `57b86c0`, `8b57b76`). This is not a new full review.

## Verdict: valid

B1 and B2 are closed. No milestone line is false. I found no blocking finding. One slip in the report is noted below; it does not block.

## CI

- `ci` run [47515524337](https://github.com/forgeron-sh/codebase/actions/runs/47515524337) on `8b57b76`: `scope`, `checks-report` and `check (ubuntu-24.04)` (job 145660176712) are green. The log says "1976 tests run: 1976 passed, 11 skipped" (round 1: 1971).
- `corpus` dispatch [47515522880](https://github.com/forgeron-sh/codebase/actions/runs/47515522880) on `8b57b76`: `replay` and `report` are green.
  - The proof step printed "the corpus user cannot reach the runner: no sudo, groups corpus, file commands in /home/runner/work/_temp/_runner_file_commands closed".
  - `report`: `corpus.json: OK`.
- The second dispatch, 47518460606, was still `in_progress` when this was written, so it is not cited.
- `codebase check --strict`: 0 errors. `--delegates` was not available: `gitleaks` is not on the PATH here. I found no secret in the diff when I read it.

## B1: closed

Fix: `in_copy` now builds both branches through `under()` (`crates/codebase/src/cache/verify.rs:469-470`), which rebuilds the path from its components, so an empty `rest` adds no trailing `/`.

My own reproduction, a scratch script in `/tmp/r2b1`, outside the repository:
- the real binary (`cargo build -p codebase`) and a real git repository with a workspace;
- an alias `<base>/alias -> <repo>`;
- a file link `packages/a/side/log.txt -> <base>/alias/logs/new.txt` that exists;
- a task that runs `cat side/log.txt > out/r.txt`;
- a digest of the repository and the alias taken before and after `cache verify` and `cache verify --fix`. It covers paths, types, modes, link targets and file hashes, `.git` excluded.

| Binary | `verify` | `verify --fix` | Tree digest | Left in `TMPDIR` |
| --- | --- | --- | --- | --- |
| `8b57b76` | `reproducible`, exit 0 | `reproducible`, exit 0, record kept | unchanged | nothing |
| `77570e3` | `NOT REPRODUCIBLE ... CBK-0611`, exit 1 | exit 1, "removed the record of packages/a#side" | unchanged | nothing |

Tests run at `8b57b76`:
- `cargo test -p codebase --test cache_verify`: 14 passed.
- `--bin codebase cache::verify`: 3 passed (`a_path_is_resolved_through_its_links_as_the_kernel_does`, `an_absolute_target_through_another_spelling_of_the_root_points_into_the_copy`, `the_copy_leaves_the_skipped_paths_out_and_keeps_links_as_links`).

C1 line 1 now holds for a link through an alias of the root.

## B2: closed

- **The route through the runner's file commands is closed, and checked on every run.**
  - The corpus runs as the user `corpus`, through `sudo -u corpus -H /usr/bin/env -i`. That user has no sudo and no group but its own. `cron` and `at` are denied to it.
  - Before the replay, a step tries each route as that user and fails the job if one works: `sudo -n`, the groups, each `$GITHUB_*` file-command file and its directory, `$RUNNER_TEMP`, the checkout, `/opt/corpus`, and `/proc/<runner shell>/environ`. On the runner it reported every route closed.
  - After the replay, every process of `corpus` is killed and checked gone. The runner then copies the report into its own 0700 directory and takes the seal from that copy, without `sudo`.
  - I found no later step that runs anything the corpus user can write.
  - The docker socket is not open to it either: its group is `corpus` only.
- **The docs now state the residual risk honestly.**
  - `docs/corpus.md:115` says the harness and the corpus share the user `corpus`, so the corpus can rewrite the report while the replay runs, and the seal proves nothing about that.
  - `docs/corpus.md:140` (Limits) says the seal proves only that the kept report is the one the replay left, "not that the replay was honest".
  - Root on the runner and the network are named as out of scope.
  - `report.md:50` carries a correction.
  - This is what `review.md` asked for at the least. The contract's own two-job layout cannot do better as long as the harness and the corpus share one user, so J3 and J4 hold.
- `cargo test -p xtask --test corpus_workflow`: 25 passed.
- **One bypass attempt, on a scratch worktree of `8b57b76`.** I added `sudo chmod -R a+rwx "$(dirname "$GITHUB_ENV")" "$RUNNER_TEMP"` to the replay step, after the proof step.
  - `the_committed_workflow_passes` still passes: the line checker accepts it.
  - On a real run, this line would reopen the route after the proof. The docs call these "line checks" that "the review guards", so it does not block (notebook).

## The new checks on the old code

Setup: a worktree at `77570e3` under `/tmp` with its own `CARGO_TARGET_DIR`, with only `0243d82` and `57b86c0` cherry-picked.

- `cache_verify`: 1 of 14 fails, `an_absolute_link_through_an_alias_of_the_root_to_a_file_or_a_directory_is_reproducible`.
- `cache::verify` unit tests: `an_absolute_target_through_another_spelling_of_the_root_points_into_the_copy` fails (`left: ".../copy/shared/file.txt/"`).
- `corpus_workflow`: 4 of 25 fail:
  - `the_corpus_runs_as_its_own_user_after_a_proof_and_is_sealed_once_its_processes_are_gone`;
  - `a_replay_that_is_not_isolated_from_the_runner_fails`;
  - `a_step_that_cannot_fail_or_never_runs_fails`;
  - `the_report_job_runs_the_harness_only_to_check_the_report`.

## Diff of the fix

- Every file touched is inside `touches`. No decision or mission contract was edited, and no dependency was added.
- `review.md` arrives through the orchestrator's merge.
- No assertion was weakened.
- **The report says "Test changed after its commit: none". That is not exact.** `8b57b76` also edits two tests from round 1 so they point at the report's new path:
  - `the_report_is_sealed_by_the_replay_job_and_kept_by_a_job_that_replays_nothing`, at `xtask/tests/corpus_workflow.rs:1136`;
  - `a_layout_where_the_corpus_could_rewrite_its_report_fails`, at `:1200`.

  It also rewords the doc comment of `AS_CORPUS`. Both edits follow the path the fix moved. The first is stricter than before (an exact path where it checked a prefix); the second is the same check against the new path. They are named here so the record holds them. This is a reporting slip, not a weakened check, and the fix itself is not wrong (`work/FLOW.md`, "One fix round"), so it does not block.

## Soak note

After the fix, the corpus run says `soak: week not counted`. In `mdx`, `.#format` was measured with an unstable exit status, so it is blind at all six commits. The run before the fix counted the week.

This makes no milestone line false:
- J2 asks that a blind week not count, and that is what happened.
- J3 asks for a green dispatch, not a counted week.

The cause is still unknown. It is likely the new user's environment, for example the toolchain or the PATH copied into `/home/corpus`. Until it is fixed, every weekly run of DEC-0064's eight-week soak will fail to count, so it should be found before the first scheduled run.

## Notebook candidates

- The `corpus.yml` line checker accepts a `chmod`, `chown` or `setfacl` that reopens the file commands or `$RUNNER_TEMP` after the proof step (`xtask/tests/corpus_workflow.rs:660`). Two possible fixes: refuse permission changes in `replay` other than the committed ones, or move the proof into the replay step, right before `sudo -u corpus`.
- `mdx .#format` turns unstable (exit status) under the `corpus` user, so the week is not counted. Find out why before the first weekly run.
- `fix-round-1.md` should name the two tests that `8b57b76` retargeted (see above).
