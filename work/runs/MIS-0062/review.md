# MIS-0062 review (reviewer)

**Verdict: valid.** No blocking finding.

## CI cited

`ci` run 47529144183 on head eecb4e3 (full run): `scope`, `check (ubuntu-24.04)` (nextest: 2046 tests run, 2046 passed, 11 skipped), `action` (the dogfood job), `checks-report` and every `check / ...` job are green.

## New tests

`cargo test -p xtask --test action`: 23 passed, 0 failed.

## Milestones

| Id | Check that makes it true | Read and judged |
| --- | --- | --- |
| A1 | `install::*` (9 tests) run the install script extracted from `action.yml` against a curl shim: good asset, tampered, two-line checksum, bad tag, bad `sha256`, non-Linux runner, outputs, `CODEBASE_HOME` | yes, each can fail |
| A2 | `the_save_on_a_pull_request_or_another_ref_fails`, `another_key_or_restore_keys_or_path_fail`, `the_token_anywhere_but_the_running_step_fails`, `a_run_that_decides_the_cache_or_skips_the_report_fails`, `an_expression_in_a_script_fails`, pins and composite tests, each on an edited copy | yes |
| A3 | `the_action_job_of_ci_is_what_the_contract_says` and the two "fails" tests; the job itself is green in the cited run | yes |
| A4 | `the_docs_describe_the_action`; docs/ci.md "The Action", pointers in release.md and cache.md, design/08 5.1; NB-0116 | yes |

## What I tried to break

Riskiest invariant: no pull request or fork run can save the cache, and no input reaches a shell script unescaped.

- Save step: its `if` requires `github.event_name == 'push'` and `github.ref == refs/heads/<default_branch>`. `pull_request`, `pull_request_target`, `workflow_run`, `schedule`, tags and other branches never match. There is no other `cache/save` in `action.yml`. The manual save in `docs/ci.md` has the same condition.
- Install script extracted and run with `env -i` and a curl shim. Versions refused with 0 curl calls and nothing written to `GITHUB_OUTPUT`, `GITHUB_ENV` or `GITHUB_PATH`: trailing newline, `v1\nINJECT=1`, `v1;id`, `$(id)`, backticks, `v1/../x`, `-oevil`, `v 1`, `../x`, trailing CR.
- `sha256` input refused, nothing installed: 64 hex plus trailing newline, 64 hex plus `\nX=1`, upper case, 4 chars. A valid lower-case hash that matches installs normally, and the three output files hold only the expected lines.
- Result: the invariant held. Inputs reach scripts only through `env:`; the only `${{ }}` in `with:` and `working-directory:` are not shell.

## Other checks

Tests commit (43114de) precedes the code (979b604, 6d7b45f). The three tests fixed after commit are named in the report and none is weakened. Touched files are all inside `touches`. No decision or mission contract edit beyond the mission's own status and Log. `examples/` untouched. No new dependency. Pins are 40-hex with a tag comment. No secret and no em dash in the diff.

## Notebook candidates

1. Download happens before the `sha256` input format check (action.yml install step): a bad input costs a download, harmless, but the check could come first.
2. If the install step fails, `steps.install.outputs.home` is empty and the `always()` save step would get the path `/cache` on a default-branch push. It only fails with a path error, but guard it with `steps.install.outcome == 'success'`.
3. `run` input is read with `read -r -a`: a second line is silently ignored, and whitespace only gives `codebase run` with no target.
4. The docs/ci.md manual-save snippet shows the first step without `id: setup` (a sentence below says to add it); put it in the snippet.
5. NB-0116 N1 (dogfood cannot tell its own check runs from those of `checks-report`) stands.
