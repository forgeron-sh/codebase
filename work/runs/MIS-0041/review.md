# MIS-0041: review (light lane)

**Verdict: `valid`.** No blocking finding.

Reviewed: the second-parent side of the merge `081faf4` ("merge: MIS-0041 flaky and JUnit into the session branch"), i.e. `b3742fc..544c08a` (12 commits), and the merge's own conflict resolutions in `crates/codebase/src/main.rs`, `crates/codebase/src/run/mod.rs` and `crates/codebase/src/run/process.rs`. Head of the branch at review: `43677bf`.

## Commands

No CI run exists on `081faf4` or `43677bf` (nothing was pushed for this mission; the last `ci` runs on the branch, 47091386681 and 47087329079, are on an earlier sha). macOS, Windows and `tools-real` were **not** run: the launch says Linux only. So the Linux suite was run here, on `081faf4`, with a scratch `CARGO_TARGET_DIR` outside the repository:

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1334 passed, 10 skipped, 0 failed |
| `cargo deny check` | advisories, bans, licenses, sources ok |
| `cargo xtask lint-selftest` | passed (the 4 new ban cases included) |
| `cargo xtask shop --check` | exit 0 |
| `cargo nextest run -p codebase-junit -p codebase-run` | 49 passed |
| `cargo nextest run -p codebase-contract --test reports` | 4 passed |
| `cargo nextest run -p codebase-plan --test reports` | 2 passed |
| `cargo nextest run -p codebase-report --test flaky` | 4 passed |
| `cargo nextest run -p codebase --test run_json --test run_junit --test plan_cli` | 37 passed |

## Milestones

| Id | Check that makes it true |
| --- | --- |
| S6 | `tests/fixtures/junit/{vitest,nextest,bun}/report{,-retry}.xml` (pass, failure, skip in each; nextest's `<flakyFailure>`/`<rerunFailure>`); `research/junit-xml.md` §1 (versions, commands, dates, edits listed), §4 (comparison, choice); the Log; `roxmltree = "=0.21.2"`, `default-features = false`, MIT OR Apache-2.0 (`cargo deny check` green). |
| J1 | `codebase-run/tests/document.rs` (`every_task_has_its_state_attempts_and_ends`, `every_end_and_every_skip_has_its_form`, `the_committed_schema_is_the_generated_one`, `every_document_validates_against_the_schema`); `codebase/tests/run_json.rs`: `a_run_writes_its_json_and_its_text_is_unchanged` (golden `tests/expect/run/failures.json`, durations masked, same summary golden as without `--json`), `an_interrupted_run_writes_its_json` (`interrupted` true, exit 130), `a_plan_or_contract_error_writes_nothing` (file absent, then `kept` unchanged). `tests/expect/run/*.txt` unchanged in the diff. |
| J2 | `codebase-junit/tests/junit.rs`: `each_sample_gives_its_golden_cases`, `a_rerun_inside_a_nextest_report_is_flaky`, `a_failure_then_a_pass_across_attempts_is_flaky`, `an_external_entity_reads_nothing`, `the_billion_laughs_is_refused_at_once` (< 1 s), `a_broken_report_is_an_error_not_a_panic`; `codebase/tests/run_junit.rs`: `the_cases_of_a_report_are_in_the_json_and_the_state_is_the_exit_codes`, `a_task_that_fails_with_every_test_passed_is_failed`, `..._a_stale_report_is_not_counted`, `a_report_left_by_an_earlier_attempt_is_stale`, `limits_and_missing_reports_are_recorded_and_said` (101 files, 17 MiB), `a_symbolic_link_out_of_the_project_is_not_followed`. The 64 MiB per-attempt limit has no end-to-end check (declared in the report; notebook). |
| J3 | `codebase-contract/tests/reports.rs` (accepted on a task and an override, refused entries at the entry, schema property optional); `codebase-plan/tests/reports.rs` (inherited, replaced, absent when empty); `plan_cli.rs`: `a_refused_reports_entry_is_a_contract_error` (`xunit:x`, `junit:`, `junit:/abs`, `junit:../x` through `check` and `plan`, exit 2, CBK-0560), `the_plan_json_carries_reports_when_set`, `the_committed_schema_is_the_generated_one`; `contract/tests/json_schema.rs` for `codebase-1.json` = generated. Schema diffs: one optional `reports` property each; `tests/expect/plan/` unchanged. |
| J4 | `codebase-report/tests/flaky.rs` (both lines, escaping of `%`, `:`, `,`, CR, LF; 10 vs 11 items, the `::notice`); `run_json.rs`: `annotate_github_prints_the_flaky_task_and_test_after_the_summary` (after the totals line, nothing before, nothing without the flag), `more_than_ten_flaky_items_end_with_a_notice`, `annotate_takes_github_only` (exit 2). |
| J5 | the commands above; `docs/run.md` (flags, "The run as JSON", "Reports", "Annotations", CBK-0560..0565, the limit of the same-second rule), `docs/plan.md` one sentence, `design/11` one line; `codebase-run/tests/codes.rs` (codes described once). "CI green on the three systems": **not verified** (no CI run; Linux only by the launch). |

## Process checks

- Tests before code: each milestone's test commit precedes its feat commit (bf23ab1 < 0b5b468, f9a74b2 < a0880bb, 033fda9 < 3e82740, 71402ca < 7668a42, 5c46647 < e23e69d). 71402ca does not compile on its own (declared). `run_junit.rs` changed after its commit in 3e82740: two helpers moved from JSON indexing to `pointer()`, same assertions (declared, not weakened). The two insta snapshots of `flaky.rs` were created in the feat commit 7668a42; the escaping test beside them is an inline `assert_eq!` from the test commit.
- Every touched file is inside `touches`; the mission file changed only in `status` and Log; no decision edited; `examples/` untouched; one new third-party crate (`roxmltree`, exact pin, licence allowed, banned outside `codebase-junit`, with selftest cases); no secret in the samples (host names and timestamps replaced, listed).
- No `unwrap`, `expect`, `panic`, indexing or `unsafe` in the new library code (`codebase-junit/src/lib.rs`, `codebase-run/src/document.rs`, `run/reports.rs`, `codebase-report/src/flaky.rs`).

## The merge resolution: `--json`, `--annotate` and `--observe` together

Read in `run/mod.rs` and `run/process.rs`: both sides kept; `--observe` forces `jobs = 1` and the reports are set after it; `--json` is written after the run and before the summary; the annotations are appended to the summary, then the observe report. Reports are read on `Event::Ended` (each attempt), the observe snapshot on `Event::Finished` (the last one), so neither sees the other's reads. Run from outside the repository (`codebase run t --json ... --annotate github --observe --observe-report ...`, a task failing once then passing, with reports): exit 0, stdout is the summary, the two `::warning` lines, then the observe report; the run JSON is complete (state `flaky`, `ends` exit 1 then ok, test `s / t1` flaky). Coexistence is correct. Two side effects for the notebook (below).

## What I tried to break

1. **Reports never leave the project / no symlink followed** (a repository outside the repo, under strace): a symlinked directory on the literal prefix (`junit:linkdir/*.xml`), a symlinked directory inside a `**` walk, a symlinked `.xml` file, a hard link (mtime 2020), a DTD with a `SYSTEM` entity to a file outside. Result: the prefix link and the file link recorded CBK-0562 and never opened (strace: `statx(..., AT_SYMLINK_NOFOLLOW)` only), the linked directory not entered, the old hard link `stale`, the DTD refused CBK-0563; nothing outside opened. Task state `flaky`, exit 0, as without reports.
2. **The same with a race**: a task leaving a detached process that swaps `reports/r*.xml` between a regular file and a symlink to a file outside the project. In 1 run of 25, the outside file was **read**: its test `OUTSIDE / read-from-outside` appeared in the run JSON with the path `packages/a/reports/r7.xml` and status `read`. Cause: `run/reports.rs` decides "file or link" in the walk (`entry.file_type()`), then rechecks with `fs::symlink_metadata` without testing `is_symlink()`, then `fs::File::open` follows a link (time-of-check to time-of-use). Not blocking: the J2 check (a static link) holds, the task is the repository's own code and could copy that file into `reports/` itself, only names and messages reach the JSON, and nothing is written. Fix is small (reject `is_symlink()` on the second `symlink_metadata`, or open with `O_NOFOLLOW` and `fstat` the handle).

## Findings

None blocking.

## Notebook candidates

- `crates/codebase/src/run/reports.rs:193` (the `symlink_metadata` before reading) and `:333` (`read_at_most` → `File::open`): a report swapped for a symlink after the walk is followed (reproduced 1/25 with a detached swapper). Check `is_symlink()` there, or open with `O_NOFOLLOW` (cfg-gated) and take length and mtime from the open handle.
- A hard link to a file outside the project, fresh in mtime, is read as a report: undetectable by path; worth one sentence in `docs/run.md` "limits".
- `--observe` reports a task's JUnit files (`reports/*.xml`) as written outside its outputs every run: `reports` globs are not declared writes for `observe`. Decide whether they should be (DEC-0053 keeps them out of the cache, not necessarily out of observe).
- `--json F --observe-report F` (same path): the observe report silently replaces the run JSON. Refuse equal paths as a usage error, or say it in `docs/run.md`.
- The 64 MiB per-attempt limit (CBK-0564) has no end-to-end test (coder's report).
- `walk` in `run/reports.rs` reads and sorts a whole directory listing before the 100-file limit applies: a directory with millions of entries is listed whole. Bound the names read per directory.
- `design/11` §2 says `codebase-junit` is "used by the binary only" while `deny.toml` allows `codebase-run` too (as the mission asked); align the sentence.
- `docs/cli.md` does not list `run --json` / `--annotate` (outside this mission's `touches`, MIS-0040's file): a follow-up.
- Joining `run --annotate github` to MIS-0040's Checks API posting (as the mission says).
- J5 "CI green on the three systems" is unverified for this merge: no CI ran on `081faf4`/`43677bf`; the orchestrator should get one full `ci` before merging to `main`.
