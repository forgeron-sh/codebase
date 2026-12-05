+++
id = "MIS-0064"
title = "Plan, `when` and report leftovers: the CEL parser has a known stack, a blocked step names the failure behind it, the check report is escaped and its live block is bounded"
initiative = "INI-0012"
status = "review"
depends_on = []
decided = ["DEC-0049", "DEC-0057", "DEC-0058", "DEC-0059", "DEC-0065"]
touches = ["crates/codebase-rules/src/", "crates/codebase-rules/tests/", "crates/codebase-plan/src/", "crates/codebase-plan/tests/", "crates/codebase-report/", "crates/codebase/src/run/", "crates/codebase/src/main.rs", "crates/codebase/tests/", "tests/expect/", "docs/plan.md", "docs/run.md", "docs/ci.md", "docs/cli.md", "Cargo.lock", "work/notebook/", "work/runs/MIS-0064/"]
risk = "T1"
needs_owner = []
+++

## Objective

Close what the notebook still lists open for the `when` expressions, the plan and the check report (NB-0101, NB-0102, NB-0114), except the points that need a decision. After it: the CEL parser runs on a thread with a known stack, the depth bound counts every prefix operator and a too-deep ternary gets the bound's message; a step skipped because of a failed step says which failure; the Markdown report escapes what GitHub would interpret and lists string steps in the order of the contract; the live block counts display columns, never grows past the terminal, and the step tracker is no longer quadratic; the write-only `--report-md` test proves its claim when the tests run as root.

## Why

The owner asked on 2026-12-05 to close the plan, `when` and report leftovers. They are small, in one family of crates (`codebase-rules`, `codebase-plan`, `codebase-report`, and the run output that renders the report), and each has a review finding behind it. The previous mission on them (MIS-0060) left them out on purpose.

## Constraints

### K1. The CEL text (`codebase-rules`)

- NB-0114 N3: the `cel` parse runs on a thread whose stack size is a constant of `codebase-rules` chosen so that a text at the bounds (8192 bytes, 32 levels) parses in a debug build on every system, with no `unsafe`. A thread that cannot start is a contract error, not a panic.
- NB-0114 N8: the depth rule counts each chained prefix `!` and `-` as one level.
- NB-0114 N9: a right-nested ternary over the depth bound gets the bound's message, not the parser's.
- NB-0101 N4: the `\u{a}` style escapes in a `matches` regex error are printed as the characters the author wrote (or `\n`), not as `\u{a}`.
- NB-0101 N6: a test sets undeclared variables in the process environment and runs `codebase plan`: they do not reach `env`, and `when_inputs` lists declared names only.
- NB-0101 N7 and NB-0114 N2 are only measured: a release-build timing of 4 axes x 64 values, and the largest value the bounded `map` chain makes, go to the report, no code.

### K2. Words of the plan and the report

- NB-0101 N3: a step or task skipped because a step failed, through one or several skipped steps, names the failure behind it (the failed step or task id), in the text of the final block, in `--report-md` and in `--checks github`. The run JSON schema is not changed: if `skipped` already carries the id, use it; otherwise leave the JSON as it is and say so in the report. `docs/run.md` says it in one sentence.
- NB-0114 N6: in a run with graph and string workflows, the checks and Markdown rows follow the order of the contract (the plan's order), not graph steps first.
- NB-0102 N3: `--report-md` escapes `&`, a leading `#`, `~`, `@` and the characters that make a bare URL a link, in the text it takes from the contract (step ids, workflow names); never any task output. Same function for the check run titles and summaries of `--checks github`. Tests with each character.

### K3. The live block and the tracker

- NB-0102 N1: `frame` cuts lines by display columns (wide characters count 2, combining ones 0). A new dependency is allowed only if it is exactly pinned, permissive (MIT or Apache-2.0), and passes `cargo deny check`'s config as read from `deny.toml`; otherwise a small function in `codebase-report` with a documented table.
- NB-0102 N4: the live block never has more lines than the terminal's rows minus one (rows from `LINES`, as `COLUMNS` is read today, or a fixed 24 when unknown): the lines of the instances that are not done are kept first, then the last ones done; a line says `... n more`. The final block is unchanged and lists every instance.
- NB-0102 N5: the tracker handles 4000 chained steps in well under a second in a debug build (today 15.8 s): no linear search of the steps per event. A test builds the 4000 chain and asserts the time with a generous bound (2 s debug).
- `crates/codebase/src/main.rs` is touched only if a call site needs it; keep the change minimal (another thread may edit it).

### K4. The test proof

- NB-0114 N5: the write-only `--report-md` test must fail before its fix when run as root: on Unix, when the process is root, the test runs the binary as an unprivileged uid with `std::os::unix::process::CommandExt::uid`, so that a mode 0200 file is really write-only. The report says whether the old code failed it (replay on the old code, one scratch worktree, only that test).

### Common

`AGENTS.md` (no `unsafe`, no `unwrap`, `expect`, `panic` or indexing in library code, pinned versions, no GPL), DEC-0039 (codes described once in the docs). No change to a plan or run JSON schema, to a golden except where a test names it, or to a decision. Windows must not regress. Method of DEC-0065: targeted commands locally, the gate once in CI.

## Out of scope

NB-0101 N8 (`"!unit"` on a table step, a model decision), NB-0102 N8 (random-plan test of the tracker, after N5), NB-0102 N9 (wording of DEC-0059 under `--fail-fast`, a decision), NB-0114 N1 (a sentence for DEC-0049's revisit, stays in the notebook), N2 beyond measuring, N4 (an in-flight request stopped between bytes). `--checks github` and the cache.

## Context

DEC-0049, DEC-0057, DEC-0058, DEC-0059; NB-0101, NB-0102, NB-0114; `work/runs/MIS-0060/report.md`; `crates/codebase-rules/src/expr.rs`, `when.rs`; `crates/codebase-report/src/steps.rs` (`frame`, `root_of`, `row`, `escape_md`); `crates/codebase/src/run/steps.rs`, `output.rs`, `reports.rs`, `checks.rs`; `crates/codebase/tests/run_checks.rs`, `step_rules.rs`, `cel_bounds.rs`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| K1 | The CEL text is safe on any host | New tests in `crates/codebase-rules/tests/bounds.rs` and `crates/codebase/tests/cel_bounds.rs`: a text at the byte and depth bounds parses in a debug build on a thread (run with a 2 MB test thread); 40 chained `!`, a deep right-nested ternary, each over the bound, give the bound's message; the `matches` error text has no `\u{`; `an_undeclared_process_variable_never_reaches_when` in `crates/codebase/tests/step_rules.rs`. Run: `cargo test -p codebase-rules`, `cargo test -p codebase --test cel_bounds --test step_rules`. |
| K2 | A blocked step names its failure, the report is escaped and ordered | `crates/codebase-report/tests/steps.rs` and `crates/codebase/tests/run_checks.rs`: the final block, the Markdown and the check summary of a chain `fmt` (failed) -> `lint` (skipped) -> `test` (skipped) name `fmt`; the Markdown of ids with each of `&`, `#`, `~`, `@`, `https://x` has them escaped; a mixed graph and strings run lists rows in the plan's order. Run: `cargo test -p codebase-report`, `cargo test -p codebase --test run_checks --test run_string_checks`. |
| K3 | The live block fits and the tracker is linear | `crates/codebase-report/tests/steps.rs`: a wide-character id is cut by columns (CJK id, emoji, a combining mark) and `frame` returns at most the given rows; the 4000 chained steps test of K3 N5 (fail before: 15.8 s). Run: `cargo test -p codebase-report`, `cargo test -p codebase --test run_steps` (or the existing run tests that cover the live block, named in the report). |
| K4 | The write-only test proves itself as root | `report_md_to_a_write_only_file_gets_the_table` (`crates/codebase/tests/run_checks.rs`) runs as an unprivileged uid when root and fails on the code before MIS-0060's fix (replay, named in the report). |

## Stop when

- A K3 or K2 line needs a change to a plan or run JSON schema: stop, set `blocked`, record which field.
- The tracker cannot go below 2 s on 4000 steps without a change outside `touches`: stop and record the profile.

## Log

- 2026-12-05, Ely asked to close the plan, `when` and report leftovers (NB-0101 N1 to N3 and NB-0102 N2 were already fixed by MIS-0060, the open points are those above).
- 2026-12-05, coder: K1 to K4 done on `claude/project-thread-w4u2qw` (8061ece, 87e85ea, 801561d; tests a0d35b4, 418c21a), status `review`. Report in `work/runs/MIS-0064/report.md`, leftovers in NB-0118.
