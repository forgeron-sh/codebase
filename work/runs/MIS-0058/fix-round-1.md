# MIS-0058 fix round 1 (coder)

Findings B1 and B2 of `work/runs/MIS-0058/review.md` (reviewed code `8c06e9f`, head `77570e3`). Commits on `claude/project-thread-dao92l`:

| Commit | What |
| --- | --- |
| `0243d82` | test: B1, an existing file and directory reached through an alias of the root (CLI test in `cache_verify.rs`, unit cases in `verify.rs`) |
| `51e9619` | fix: B1, `in_copy` joins without a trailing separator |
| `57b86c0` | test: B2, four new layout tests in `xtask/tests/corpus_workflow.rs` |
| `8b57b76` | fix: B2, the replay runs as a user `corpus`; the layout checker; `docs/corpus.md`; one corrected paragraph of `report.md` |
| this commit | this file, and `main` (`975b917`, the DEC-0065 method) merged into the branch |

## B1, an aliased file link became `file/` in the copy

- **Check** (`0243d82`): `cache_verify::an_absolute_link_through_an_alias_of_the_root_to_a_file_or_a_directory_is_reproducible` runs the real binary on a repository whose task reads a file link and a directory link written through `/alias -> <root>`; `verify` must say reproducible and leave the tree's digest unchanged. The unit test of `in_copy` now also compares, as strings, an existing file, an existing directory, the alias itself and the root (paths compare equal with or without a trailing separator, so a `PathBuf` comparison would not see the bug).
- **Fix** (`51e9619`): a new `under(copy, rest)` rebuilds the joined path from its components, so an empty `rest` adds nothing. Both branches of `in_copy` use it.

## B2, the corpus could reach the seal step

The review named two ways out: say in the Limits that the corpus reaches every later step of `replay`, or separate the replay (another Unix user). The fix takes the second, which is the route the review and the first report named, and which leaves the contract's two jobs, its seal and its `report` job unchanged.

- **Checks** (`57b86c0`), each on an edited copy of `corpus.yml`:
  - `the_corpus_runs_as_its_own_user_after_a_proof_and_is_sealed_once_its_processes_are_gone`: the committed file has the user, the proof step before the replay, the replay once through `sudo -u corpus -H /usr/bin/env -i`, the kill and check of the user's processes before the seal, and the seal taken from the runner's copy without `sudo`.
  - `a_replay_that_is_not_isolated_from_the_runner_fails`: the replay as the runner, without `env -i`, the proof removed or moved after the replay, the seal before the kill, a `sudoers`/`usermod`/`gpasswd`/`adduser` line, an added group.
  - `a_step_that_cannot_fail_or_never_runs_fails`: `|| true`, `|| :`, `set +e`, `continue-on-error`, an `if:` other than the three of the layout (the cheap bypasses of the review's C3 table).
  - `the_report_job_runs_the_harness_only_to_check_the_report`: `xtask corpus` in `report` other than `--check-report`, `counts=true` or `counts=false` set more than once.
- **Fix** (`8b57b76`): see `docs/corpus.md`, "The weekly job". The user `corpus` has no sudo, no group but its own, no cron or at. A step proves, before the replay, that it cannot use sudo, write the runner's file-command files or their directory, `$RUNNER_TEMP`, the checkout or `/opt/corpus`, nor read the runner shell's environment. The replay runs as that user with a clean environment (no `GITHUB_*`). Afterwards every process of the user is killed and checked gone, the report is copied into a runner directory (0700) and sealed there.
- **What is still not protected**, written in `docs/corpus.md` (the list under "What this layout protects") and in Limits: the harness and the corpus run as the same user, so the corpus could rewrite the report during the replay; the seal proves only that the kept report is the one the replay left. Becoming root on the runner, and the network, are out of scope.
- Tests changed after their commit: two tests of the first round, `the_report_is_sealed_by_the_replay_job_and_kept_by_a_job_that_replays_nothing` and `a_layout_where_the_corpus_could_rewrite_its_report_fails`, are retargeted by `8b57b76` to the report's new path (`/home/corpus/out/`, `corpus-sealed/`); nothing they check is weakened (`review-2.md`). The checker itself lives in `corpus_workflow.rs`, so `8b57b76` also changes the `layout_problems` rules there.

## Runs

- `ci` run [47515524337](https://github.com/forgeron-sh/codebase/actions/runs/47515524337) on `8b57b76`: `scope`, `checks-report` and `check (ubuntu-24.04)` green.
- `corpus` dispatch [47515522880](https://github.com/forgeron-sh/codebase/actions/runs/47515522880) on `8b57b76`: `replay` and `report` green. The proof step printed "the corpus user cannot reach the runner: no sudo, groups corpus, file commands in /home/runner/work/_temp/_runner_file_commands closed". Summary: `15 repositories, 90 commits, 0 false hits, 0 missed affected, 0 errors, 177 hits, 301 misses`; `report` checked the seal (`corpus.json: OK`).
- That run says `soak: week not counted`: six commits of `mdx .#format` are blind. The run before the fix (`47509663604`, as the runner's user) counted the week. Not a finding of this round (no false hit, no milestone line depends on a counted week), but the cause (likely the format task's exit status differing under the new user) is to be found before the first weekly run counts; see the notebook.
