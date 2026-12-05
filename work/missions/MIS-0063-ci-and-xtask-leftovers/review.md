# MIS-0063 review (reviewer)

Verdict: valid. No blocking finding.

Reviewed head 25e4818 (`git diff origin/main...HEAD`), PR 68.

## CI cited

`ci` run 47530326344 on 25e4818: completed, success. `check (ubuntu-24.04)` success (14:24:32 to 14:28:38, 4 min 6 s), `checks-report` success, `scope` success. This is the gate for fmt, clippy and workspace tests; I did not run them.

## New tests, run by name

`cargo test -p xtask --test scope --test corpus_workflow --test corpus --test release_workflow`: scope 27, corpus_workflow 27, corpus 8, release_workflow 20, all pass. The committed `release.yml` and `corpus.yml` pass their checkers (`the_committed_workflow_passes` in both files).

## Milestones

| Id | Check that makes it true |
| --- | --- |
| J1 | `scope.rs`: `a_run_with_a_red_checks_report_is_not_a_b`, `a_run_with_a_green_checks_report_is_a_b`, `a_run_without_a_checks_report_job_is_still_a_b`; jq in `scope.sh` line 159 to 166; `docs/ci.md` updated. |
| J2 | `corpus_workflow.rs`: `a_permission_change_after_the_proof_fails`, `an_env_variable_named_like_a_keyword_is_accepted_but_a_key_is_not`; `corpus.rs`: forged `soak` exits 2; `check_report` in `xtask/src/corpus/mod.rs` recomputes the soak; `docs/corpus.md` updated. |
| J3 | `release_workflow.rs`: `publish_refuses_the_constructs_a_line_scan_cannot_read`, `publish_creates_the_release_only_as_the_committed_workflow_does`; `docs/release.md` updated. |
| J4 | CI `check` runs `codebase check` (green); notebook items marked with the test named; NB-0117, flow-log row and INI-0010 Log present. NB-0100 measure: three runs, 3 min 25 s to 4 min 14 s, under 5 minutes; my run of this head took 4 min 6 s, consistent. |

Tests precede code in each pair of commits (ba55cc7/b5358b6, a66ab27/d4750b9, 259dd98/cec7715). `xtask/src` has no `unwrap`, `expect`, `panic` or indexing in the diff. No dependency added, no decision edited, no `examples/` change, no secret.

## What I tried to break

Riskiest invariant: the `release.yml` publish checker still refuses a bypass. I extracted `foreign_code` and `commands` into a scratch file outside the repository and fed it constructs beyond the tested ones.
Refused as intended: `${x@P}`, `GH_REPO=o/r gh release create`, `set +e`, `<<<`, `test ... -a ... -eq`.
Accepted (not refused), all outside the J3 list and none involving a literal `$(` or backtick:
- quoted or escaped operators: `[ "$TAG" "-eq" 1 ]`, `[ "$TAG" '-eq' 1 ]`, `[ "$TAG" -\eq 1 ]`, `test "$TAG" -e\q 1`;
- quoted `printf "-v" X y` and `printf '-v' X y`;
- other arithmetic or indirect expansions of a value: `${!TAG}`, `$[TAG]`, `${TAG:TAG}`, `${ASSET:0:TAG}`.
These are the same class as the listed ones (a variable value, such as `TAG`, evaluated as an expression runs a subscript command substitution). They do not make a J3 line false, the checker is a review guard and not a sandbox (contract Constraints), and the contract names the exact constructs. They go to the notebook.

`scope.sh` red job: the jq selects `checks-report` and every `check (...)` job and requires `conclusion == "success"` for all, so a null, skipped, cancelled or failed job rejects. Jobs are read with `per_page=100`. The red case is covered by the four-conclusion test. Not broken.

Outside the contract's `touches`: `work/flow-log.md`, `work/initiatives/INI-0010-...md` and the mission file itself changed. J4 asks for the first two explicitly, so I do not count them.

## Notebook candidates

1. `release_workflow.rs` `foreign_code`: refuse a quoted or escaped test operator and a quoted `-v` for `printf` (test the unquoted word after stripping quotes and backslashes), or refuse any `[`/`test` operand beginning with `-` other than a short list (`-f -d -n -z -e`).
2. `foreign_code`: refuse `${!`, `$[` and `${...:` with a non-numeric offset, which evaluate a variable as arithmetic or as a name.
3. `touches` of this mission omitted `work/flow-log.md` and `work/initiatives/` that J4 requires; fix in the next contract template.
4. Test counts of the CI `check` job were not visible through the jobs API; the review cites the job conclusion only.
