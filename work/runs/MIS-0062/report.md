# MIS-0062 report (coder)

## What I built

`action.yml` at the root of the repository: a composite action named `setup-codebase`, used as `uses: forgeron-sh/codebase@<tag>`.

- **Install** (step `install`): refuses a runner that is not Linux x86_64, checks the tag against `^[A-Za-z0-9][A-Za-z0-9._+-]*$` before any download, downloads over https only (`--proto '=https' --tlsv1.2`), reads the `.sha256` file as one non-empty line in either `sha256sum` spelling (or, when the input `sha256` is given, checks that hash instead and does not download the file), compares the hash, and only then installs the binary in `~/.codebase/bin`, adds it to `GITHUB_PATH`, sets `CODEBASE_HOME=~/.codebase` through `GITHUB_ENV` and writes the outputs `version` and `home`. Inputs reach the script only through `env:`.
- **Cache**: `actions/cache/restore` (v4.2.0, commit `1bd1e32a...`) of `$CODEBASE_HOME/cache` with the coarse key and the two `restore-keys` of the contract; `actions/cache/save` after the `run` step, with `always()`, not after an exact hit, and only for a push to the default branch. With `run` empty a notice says that the action cannot save and points to `docs/ci.md`; the output `cache-key` is the key to give to the manual save.
- **Run**: `codebase run <targets>` with `--report-md "$GITHUB_STEP_SUMMARY" --checks github` when `report` is `true`, in `working-directory`, with the input `token` as `GITHUB_TOKEN` in this step only. A target that starts with a dash is refused. No cache flag is ever added.
- **Dogfood**: the job `action` of `ci.yml` (permissions `contents: read`, `checks: write`, 15 minutes, skipped when `scope` says `reduced`) makes a copy of `tests/fixtures/run/checks-report/` a repository, uses `./` with `run: check`, then fails unless the binary is on the `PATH`, the version is `v0.1.0`, `CODEBASE_HOME` is the action's home, the cache key is output, and (push or same-repository pull request) the check run `check / fan-a` exists on the commit.
- **Docs**: `docs/ci.md` section "The Action" (usage, inputs, outputs, install, cache rule, manual save, tag), pointers in `docs/release.md` and `docs/cache.md`, `design/08` 5.1 aligned, notebook note NB-0115, a row in `work/flow-log.md`.

Pins confirmed with `git ls-remote`: `actions/cache` `refs/tags/v4.2.0` is `1bd1e32a3bdc45362d1e726936510720a7c30a57`; `actions/checkout` `refs/tags/v4.2.2` is `11bd71901bbe5b1630ceea73d27597364c9af683`. The tag `v0.1.0` of this repository exists on origin.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| A1 install, `CODEBASE_HOME`, inputs and outputs | `install::a_good_asset_is_installed_and_put_on_the_path`, `codebase_home_is_under_the_home_and_the_outputs_are_set`, `both_spellings_of_the_checksum_line_are_read`, `a_tampered_asset_is_refused_with_nothing_on_the_path`, `a_checksum_file_that_is_not_one_line_of_the_asset_is_refused`, `a_version_that_is_not_a_tag_is_refused_before_any_download`, `a_sha256_input_replaces_the_checksum_of_the_release`, `a_bad_sha256_input_is_refused_with_nothing_on_the_path`, `a_runner_that_is_not_linux_x86_64_fails_and_says_so` (the script is extracted from `action.yml` and run with `bash -eo pipefail` against a fake release served by a `curl` shim) | pass |
| A2 cache, save on the default branch only, `run`, `report` | `the_committed_action_passes`, `an_action_that_is_not_composite_fails`, `an_action_not_pinned_by_a_commit_or_a_third_party_one_fails`, `an_expression_in_a_script_fails`, `a_script_not_under_bash_fails`, `a_weaker_tag_check_fails`, `the_save_on_a_pull_request_or_another_ref_fails`, `another_key_or_restore_keys_or_path_fail`, `the_token_anywhere_but_the_running_step_fails`, `a_run_that_decides_the_cache_or_skips_the_report_fails` (each rule is shown failing on an edited copy) | pass |
| A3 dogfood job | `the_action_job_of_ci_is_what_the_contract_says`, `a_wider_or_unbounded_action_job_fails`, `an_action_job_that_uses_another_action_or_an_unpinned_one_fails` (shape: permissions, `scope`, timeout, `uses: ./`, pins, no version); the job itself runs in the gate | shape passes; job not run locally |
| A4 documented | `the_docs_describe_the_action`; `cargo run -p codebase -- check` at the root: 0 errors, 0 warnings, 1 info | pass |

Commands run: `cargo test -p xtask --test action` (`cargo nextest` is not installed in this session, so the same tests ran with `cargo test`), `cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings` (clean). The workspace tests were not run.

## Tests fixed after their commit

Three expectations of the tests commit were wrong and were fixed in the A2 commit, none weakened: the `restore-keys` block scalar keeps the empty line after it, so the comparison trims the end; the edit of the `--proto` value expects the message "https only" (the order message was the wrong one); the test of a secret elsewhere puts it in an `env` of the running step instead of replacing the input default, which a different rule already reports.

## Decisions where the contract left room

- `CODEBASE_HOME` is `$HOME/.codebase`, the binary is in `$CODEBASE_HOME/bin`; only `$CODEBASE_HOME/cache` is cached.
- The output `cache-key` is the `cache-primary-key` of the restore step, so it is empty with `cache: false`.
- With `sha256` given, the `.sha256` file is not downloaded (the input replaces it).
- A step `Say how to save the task cache` prints a notice when `cache` is on and `run` is empty.
- Targets starting with a dash are refused: the input is targets, not flags.
- The A1 commit holds the install step alone; the full-file test passes from A2.

## What I could not do

- The job `action`, the cache restore and save, and the posting of the check runs cannot be run outside GitHub Actions: they are exercised by the gate on the pull request. In particular the version `v0.1.0` of the binary is assumed to have `run --checks github` and `--version`.
- The dogfood job cannot tell its own check runs from those of `checks-report` (same workflow, same names): NB-0115 N1.
- No pull request was opened and nothing was merged, as asked. The tag that holds `action.yml` is a post-merge step of the owner (mission Log).
