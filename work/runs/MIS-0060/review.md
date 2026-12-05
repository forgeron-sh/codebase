# MIS-0060 review

Verdict: **valid**. No blocking finding.

Reviewed commit 4d12f1b0ad56dab1265e0dfa26e78a1466e8ed34 (PR #64), against 882d32a.

## CI

At 4d12f1b the Linux job `check (ubuntu-24.04)` (check run 145682106394), `checks-report`, `scope` and the `check / ...` runs of the checks-report fixture are all `success`. It was still running when I started and I waited for it. I did not run the workspace tests, fmt or clippy.

## New tests, run by name

| Test file | Result |
| --- | --- |
| `codebase-rules --test bounds` | 7 passed |
| `codebase-plan --test when_total` | 2 passed |
| `codebase --test cel_bounds` | 3 passed |
| `codebase --test run_string_checks` | 4 passed |
| `codebase --test step_rules` | 6 passed |
| `codebase --test run_checks` | 16 passed |
| `codebase --test run_checks_github` | 16 passed |

## Milestones

| Id | Covering check, read | Holds |
| --- | --- | --- |
| J1 | `bounds.rs` and `cel_bounds.rs` hold 80 `(`, 100 `[`, 34 chained maps and one byte over 8192, for a rule (CBK-0303) and a `when` (CBK-0578), through `check` and `plan`. A test walks `layers/`, `examples/` and `tests/fixtures/`. The at-bound chain has a deadline test. | yes |
| J2 | `when_total.rs`: 256 instances give one error, and `plan_with_deadline` gives CBK-0364. | yes |
| J3 | `run_string_checks.rs` with the goldens `tests/expect/run/strings-check.*`, and `checks_github_posts_one_check_run_per_string_step`. The goldens are stored output of the old binary. No existing golden changed. | yes |
| J4 | `run_checks.rs` (`/dev/null`, write-only, low limit), `run_checks_github.rs` (deadline, interrupt). | yes |
| J5 | `step_rules.rs`: alias, CBK-0554, hint, `extends`, `codebase:check` refused. | yes |
| J6 | Front matter, marks and `NB-0112` are present. Three `fixed` marks sampled (below). | yes |

## Sampled `fixed` marks

- NB-0101 N1: `bounded` in `crates/codebase-rules/src/expr.rs` exists, and so do `bounds.rs` and `cel_bounds.rs`.
- NB-0102 N12: `run_string_checks.rs` exists, and so does `checks_github_posts_one_check_run_per_string_step` in `run_checks_github.rs`.
- NB-0099 point 1: `unknown_builtins` in `crates/codebase-contract/src/workflow.rs` exists, and so does the `step_rules.rs` test it names.

## Attempt to break the riskiest invariant

I wrote `when` texts in a scratch repository outside the repository and ran the debug `codebase plan check`. None aborted.

| Text | Exit | Outcome |
| --- | --- | --- |
| 4000 and 8100 chained `!` | 0 | evaluated |
| 8100 chained `-` | 0 | evaluated |
| 1000 chained `&&` | 0 | evaluated |
| 1000 chained `\|\|` | 0 | evaluated |
| 500 right-nested ternaries | 2 | parser syntax error, CBK-0578 |
| 700 left-nested ternaries | 2 | length bound |
| 3000 chained `+` | 2 | length bound |
| 1900 chained `+` | 2 | depth bound, CBK-0578 |
| 1000 chained `==` | 2 | depth bound, CBK-0578 |
| 1500 nested `in` | 2 | depth bound, CBK-0578 |
| 1500 nested `{1:` | 2 | depth bound, CBK-0578 |

Unary chains and `&&` or `||` chains are not counted by the depth rule, but the parser and evaluator handled 8100 of them without a stack problem.

## Replay on old code

I did not replay on 882d32a. The report's replay is not checked. I only checked that J1's hostile tests are written to fail there, as NB-0101 N1 records the aborts.

## Other rules checked

- Tests were committed before the code in each J pair, and the report names the test changes after commit.
- One new dependency-free change set: `Cargo.lock` is untouched.
- `examples/` did not change.
- No decision was edited. The mission file changed only in its status and Log.
- No secret in the diff.

## Notebook candidates

1. The depth rule does not count a chain of unary `!` or `-`. It is safe today because the parser flattens them, but a parser change could make it recurse. Add a unary count, or a test with 8000 `!`, to NB-0112.
2. A right-nested ternary hits the parser's own error before the depth bound, with a less clear message than the bound's.
3. The report says the write-only test passes on old code because it ran as root. That test guards nothing unless it runs as a non-root user.
