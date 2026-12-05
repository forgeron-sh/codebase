# MIS-0060 report (coder)

Branch `claude/project-thread-gaqdd1` from 882d32a, PR #64.

## What I built

- **J1.** `codebase_rules::bounded` runs before the CEL parser.
  - It refuses a text over `MAX_EXPR_BYTES` (8192). A rule gets CBK-0303 and a `when` gets CBK-0578.
  - It also refuses a text deeper than `MAX_EXPR_DEPTH` (32). The depth counts open brackets, each chain link (`.f(...)`, `[i]`) and each binary operator in the current term. A closed bracket adds its own peak plus one to the term that holds it. `&&`, `||`, `?`, `:` and `,` start a new term. Strings (raw and triple-quoted too) and `//` comments are skipped.
  - The error names the line and column and the bound.
  - `docs/plan.md` says the per-evaluation deadline does not bound one allocation and that these bounds do.
- **J2.** The `when` evaluations of one plan stop at the first error of each step. They share `when::PLAN_DEADLINE` (10 s) through `evaluate_until`, and past it the plan stops with CBK-0364. `codebase_plan::plan_with_deadline` exposes the total deadline to tests.
- **J3.** `codebase_plan::string_steps` reads the `workflow_steps` of a workflow of strings. With `--report-md` or `--checks`, the run adds those steps after the graph steps and splits their reports from the graph's. Markdown and checks get one check per string. JSON, the summary and the final block see only the graph steps, so without the flags nothing changes.
- **J4.** These are the edges of the two outputs:
  - `append_markdown` opens the file for append only and reads its last byte through a separate open, which may fail without a warning. That covers `/dev/null` and a write-only file.
  - A limit below the heading writes the heading and the "not shown" row.
  - `codebase_github::Limits { until, stop }` gives each request the time left, capped at 60 s, and polls the stop flag every 100 ms during retry waits.
  - `--checks github` has a total deadline `CHECKS_DEADLINE` of 60 s; the debug env `CODEBASE_TEST_CHECKS_DEADLINE_MS` lowers it for tests. The interrupt flag of the run is shared with the posting. Both end in the existing CBK-0551 partial warning, with their own reason.
- **J5.** These are the small step rules:
  - Platform aliases match the run's platform (`same_platform`).
  - A matrix over a `codebase:` built-in gets CBK-0554.
  - An unset declared `env.X` gets the `has(env.X)` hint.
  - `check --contract` on a text with `extends` keeps the unknown built-in problems.
  - `docs/cli.md` says `codebase run codebase:check` is refused.
- **J6.** The ten notes of K5 have TOML front matter and stay `open`. Each point is marked **fixed (MIS-nnnn)** with its test, **obsolete** with a reason, or "Still open". `NB-0112` holds the leftovers and the sentence for DEC-0049's revisit.

## Milestone to check

| Id | Check | Tests |
| --- | --- | --- |
| J1 | hostile texts exit 2, never a signal; at-bound chain within deadline; corpus still compiles | `crates/codebase-rules/tests/bounds.rs` (7), `crates/codebase/tests/cel_bounds.rs` (3) |
| J2 | one error per step; CBK-0364 past the total deadline | `crates/codebase-plan/tests/when_total.rs` (2) |
| J3 | MD table, three check runs, byte identity without flags | `crates/codebase/tests/run_string_checks.rs` (3 + goldens `tests/expect/run/strings-check.*`), `run_checks_github.rs::checks_github_posts_one_check_run_per_string_step` |
| J4 | /dev/null, write-only, low limit, deadline, interrupt | `run_checks.rs` (3 new), `run_checks_github.rs::a_server_that_never_answers_stops_at_the_total_deadline`, `::an_interrupt_during_the_posting_stops_it` (Unix) |
| J5 | alias, CBK-0554, `has(...)` hint, `extends`, `codebase:check` refused | `crates/codebase/tests/step_rules.rs` (6) |
| J6 | front matter, marks, NB-0112 | `work/notebook/` NB-0051 to NB-0103 of K5, `NB-0112-mis-0060-leftovers.md` |

## Where the contract left room

- The length bound is 8192 bytes, not 4096: the existing `when.rs` budget test holds a 4814-byte expression.
- The depth bound is 32, and a closed bracket's depth carries into the enclosing term. My first measure (24, brackets not carried) let 8 chained `map` calls with 16-term `s + ... + s` bodies through. That is an allocation bomb, now refused by `a_chain_of_calls_that_each_multiply_a_string_is_refused`. At the bound, 9 chained `['a'].map(s, s + s)` calls are accepted. They evaluate in 1.92 ms in release.
- Being stopped by the deadline or an interrupt reuses CBK-0551. The only new code is CBK-0554, so CBK-0555 to CBK-0558 stay free.
- String steps are scheduled only when `--report-md` or `--checks` is given. That is how the byte identity holds without the flags.
- Release check: the `cel_speed` gate still passes (100k trivial evaluations in 107 ms).

## Replay on the old code

This replay ran in a scratch worktree at 882d32a.
- J1: `bounds.rs` aborts with a stack overflow, and so do both hostile tests of `cel_bounds.rs`. The at-bound test passes there, so it is not a guard.
- J2: the 256-instance test fails.
- J4: the `/dev/null`, low-limit, deadline and interrupt tests fail. The write-only test passes there too, because the session ran as root (NB-0112 N5).
- J5: four tests fail: alias, CBK-0554, hint and extends. `codebase_check_is_no_target_of_the_command_line` pins unchanged behaviour.

## Tests fixed after their commit

- `run_checks_github.rs::no_workflow_among_the_targets_posts_nothing_and_says_so`: its target `plain` became `build test`. `plain` is now a workflow of strings and is posted.
- `step_rules.rs::a_matrix_over_codebase_check_is_cbk_0554`: the expected source line was 15 and is 11.
- `bounds.rs` and `cel_bounds.rs`: the depth went from 24 to 32, and the at-bound chain count changed with the new measure (commit bd662de).
- Two tests were committed with their code, not before it, because they name API that did not exist before: `when_total.rs::past_the_total_deadline_the_plan_stops_with_cbk_0364_and_the_step` (`plan_with_deadline`) and `step_rules.rs::cbk_0554_is_a_code_of_the_contract_described_once_in_docs_plan`.

## What I could not do

- I did not see the write-only test fail on the old code, because the session ran as root.
- The debug-build stack depth on Windows (1 MB main stack) was not measured (NB-0112 N3).
- I ran targeted tests only (DEC-0065). `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. CI is the gate.
