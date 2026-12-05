# MIS-0059 review (reviewer)

**Verdict: valid.** No blocking finding. One serious non-blocking finding (N1): the allowlist checker of `publish` can still be bypassed with quoting and with `printf -v`; see below.

## CI cited

`ci` run 47521481535 on b1fe085: completed, success. Linux job `check (ubuntu-24.04)` (id 145678676075): success, Tests step `1985 tests run: 1985 passed, 11 skipped`; `scope`, `checks-report`, fan jobs green. (The earlier run on 126761e failed because that commit only had the tests; ignored.)

## New tests, run by name

- `cargo test -p xtask --test release_workflow`: 18 passed.
- `cargo test -p codebase --test ci_install --test check_workflow`: 14 + 3 passed.
- Also checked: `cargo build -p codebase && ./target/debug/codebase check` exits 0; `cargo xtask shop --check` clean (tree unchanged); `git ls-remote https://github.com/actions/checkout refs/tags/v4.2.2` = `11bd71901bbe5b1630ceea73d27597364c9af683`, the pin in the template and both examples (the only `uses:` of the generated file).

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | `release_workflow`: `publish_runs_only_the_commands_of_its_allowlist` (14 bypasses of review 2, with and without `shell: bash`), `publish_still_refuses_what_the_denylist_refused`, `publish_accepts_the_commands_of_its_allowlist`, `publish_with_another_shell_fails`, `publish_with_another_environment_fails`, `the_committed_workflow_passes`. | yes (but see N1) |
| J2 | `ci_install`: `the_binary_spelling_of_sha256sum_is_accepted`, `a_checksum_file_of_two_lines_or_of_another_name_is_refused`, `a_bad_tag_gets_a_message_that_names_it_and_the_rule`, golden `check-from-release.yml`. | yes |
| J3 | `check_workflow::every_action_of_the_generated_check_yml_is_pinned_by_a_commit`, goldens, `shop --check` clean, root `codebase check` exit 0 (run by me). | yes |
| J4 | CHANGELOG of `base` 1.4.0, `docs/release.md`, `docs/update.md`, notebook NB-0110 N4 / NB-0111 N1 N2 N4 N6 N7 updated; workspace gate = the CI run above. | yes |

## What I tried to break

**The `publish` allowlist (checker copied unchanged to a scratch crate in `/tmp/atk`, fed edited `run` blocks; bash 5.2.21 used to confirm the effect).** The checker returned no problem for each of these, and bash really runs the foreign code:

1. `echo $'a\'b' ; id ; echo $'c\'d'`: the checker's quote tracker treats `\` as literal inside `'...'`, but in `$'...'` (ANSI-C quoting) `\'` is an escaped quote, so its state is inverted and `; id ;` is read as quoted text. Bash printed `a'b`, then `uid=0(root)...`, then `c'd`. This runs any command.
2. `printf -v x '%s%s' '$' '(id)'` then `echo "${x@P}"`: builds `$(` at run time, so the `$(` ban never sees it; `@P` expands it. `id` ran.
3. The same `x` with `test -v "a[$x]"` (command ran, then an arithmetic error) and `[ "a[$x]" -eq 1 ]`: operand arithmetic evaluates the substitution.
4. `printf -v PS4 '%s%s' '$' '(id)'` then `set -x`: PS4 is expanded on every traced command; `id` ran.
5. `printf -v PATH '%s' dist` then `ls`: a file `dist/ls` ran (`PWNED`). `printf -v` can set any variable (`PATH`, `IFS`, `PS4`) although the allowlist reads as inert.

Refused as intended: `id`, `echo hi\<newline>; id`, a command after a comment line, every bypass of review 2, `gh` other than `release create`, `GITHUB_ENV`/`GITHUB_PATH`, `>`, `<<`, backtick, `$(`, `<(`. `ls < file` is accepted (harmless).

The mission's allowlist names `printf` and `test`/`[`, so (2) to (5) follow from the list itself, not from a coder error; (1) is a parser bug in `commands()` (xtask/tests/release_workflow.rs, the `'\''` arm, ~line 380). The limit is real for a job holding `contents: write`, but a person who can edit `release.yml` can also edit the checker, so the checker guards against review slips, not against a hostile author.

**`Check the files` step, rewritten.** I extracted the committed script and ran it in scratch directories with `ASSET` set: good directory exit 0; extra file in `dist` exit 1; asset changed after the checksum exit 1; wrong hash in the `.sha256` exit 1.

**Replay on old code (`b997fa3`, scratch worktree, own target dir, since removed).** With the new test files copied over: `ci_install` fails 4 (`a_bad_tag_gets_a_message_that_names_it_and_the_rule`, `a_checksum_file_of_two_lines_or_of_another_name_is_refused`, `the_binary_spelling_of_sha256sum_is_accepted`, `the_workflow_of_a_gh_policy_is_the_golden_one`); `check_workflow::every_action_of_the_generated_check_yml_is_pinned_by_a_commit` fails; `release_workflow` fails 3 against the old `release.yml` (`the_committed_workflow_passes`, `publish_accepts_the_commands_of_its_allowlist`, `a_block_scalar_with_an_indicator_hides_no_following_key`, because the old step uses `cd`/`find`/`if`). The checker lives in the test file, so I also ran the old checker (`b997fa3` test file) on the bypass scripts of review 2: `"dist/$ASSET" --version`, `perl -e`, `awk`, `. dist/x`, backtick `id`, `>> "$GITHUB_PATH"`, `ls | xargs id` all returned no problem there, so the new cases do fail on the old checker.

**Process checks.** Tests committed before code in each pair (126761e before fda77fc, 0e6ff89 before 716b48a, 51c9229 before c0252ba). No decision edited; the mission file changed only in `status` and `Log`. `examples/` and `codebase.lock` changes match what `cargo xtask shop` and `codebase lock` produce (`shop --check` clean). No dependency added; no secret in the diff. The one test changed after its commit (`base_layer_update`) is named in the report.

## Findings

- **N1 (non-blocking, serious).** The allowlist of `publish` is bypassable as listed above (ANSI-C quoting parser desync; `printf -v` plus `${x@P}`, `test -v`, `-eq`, `PS4`/`PATH`). Mission line J1 asks for the review-2 bypasses to be refused, which holds. Suggested next step: make `commands()` treat `$'...'` with backslash escapes, refuse `$'`, `@P`, `-v`, `printf -v`, `set -x`/`-o` options other than `-euo pipefail`, and `[`/`test` with `-v`, `-eq`.. or reduce the list (`printf`, `test`).
- **N2 (non-blocking).** `docs/ci.md` is modified but is not in the mission's `touches` (`docs/release.md`, `docs/update.md` only). One line, consistent with the change; the report does not name it.
- **N3 (non-blocking).** `gh release create` is accepted with any arguments (`--repo other/repo`, `--target`, `--notes-file`); only the subcommand is held.

## Notebook candidates

- N1, N3 above (checker hardening).
- N2: `touches` of a doc-changing mission should list `docs/ci.md`, or the line stays out.
- The fourth Constraint (a line printed by `codebase update`) stays documented only, as the contract allows: a mission on `crates/codebase/src/update.rs` is needed to print it.
