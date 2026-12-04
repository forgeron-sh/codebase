# MIS-0050 review, round 2 (reviewer, full lane, fresh reviewer)

Reviewed: the fix round as merged on `claude/optimistic-ptolemy-frzxhv`, head 8d8350d (fix commits c61aed9, 10c9efb, d68f463, c629201, 41e4840; base of round 1 was 5c019fe).

## Verdict: not valid

B2 is fixed. B1 is fixed for the case of the review, but the way it was fixed (the workflow checks are skipped for any text that has `extends`) opens a hole of the same kind in the other direction: a problem that the merge hides is no longer reported. One blocking finding (B3).

### Blocking finding

**B3. A duplicate id, or a table whose id is a string step of the same text, is not reported when the text has `extends` and the workflow is also defined by a layer.**
`crates/codebase-contract/src/validate.rs:47-52` skips `checker.workflows()` for a text with `extends`. The merge (`merge_steps`, by id) collapses the repository's own duplicates (the later table replaces the earlier one), so `merged_workflows` (`crates/codebase/src/extends.rs`) never sees them. G1 and the J1 line say "two tables with one id in one text, or a table whose id is the text of a string step of that text" is a contract problem (CBK-0567) found by `check` and by every command that loads the contract. In round 1 this was reported (the text was checked alone); now it is accepted silently.
Repro, from a scratch repository outside this one (the fixture `tests/fixtures/plan/workflow-layered` with its layer defining `lint`, `test`, `extra` and workflow `ci`), the new release binary:
- repository text `extends = ["path:layer"]` and `[workflows.ci] steps = [ { id = "x", targets = ["test"] }, { id = "x", targets = ["lint"] } ]`: `codebase check` exit 0, `codebase plan ci` exit 0 (the second `x` silently wins).
- same with `steps = [ "lint", { id = "lint", targets = ["test"] } ]` (table id equal to a string step of the same text): `check` and `plan ci` exit 0.
- the same two texts for a workflow the layer does NOT define (`mine`), or with no `extends`: CBK-0567, exit 2, as G1 says. So the outcome depends on whether a layer happens to define the workflow.
Fix: keep checking, per text, the rules that need no other text (CBK-0566 id, CBK-0567 duplicates and table-equals-string, CBK-0569 self need, CBK-0572 empty target, the gate with no `needs` of a table), and skip per text only what needs the whole workflow (CBK-0568 unknown need, CBK-0570 cycle, "workflow has no steps", names of CBK-0539), which `merged_workflows` finds after the merge. Add a test in `crates/codebase/tests/plan_steps.rs` with a repository text that has `extends`, a workflow of the layer and a duplicate id.

## B1 and B2, re-verified from my own code

Scratch repository built from `tests/fixtures/plan/workflow-layered` (layer: tasks `lint`, `test`, `extra`; workflow `ci` = string `lint`, table `unit`, gate `done` needs `lint`, `unit`, table `extra`), real git repository, `codebase lock`, new release binary; each case run with `check`, `plan ci` and `run ci`.

| Case (repository text) | Result |
| --- | --- |
| A. replaces `unit` (needs `lint`) and `done` (needs `unit`, `extra`), `lint` and `extra` only in the layer | `check` exit 0, `plan ci` exit 0 with the steps `lint, unit, extra, done`; `run ci` gets as far as the PATH check (CBK-0533, exit 4, my sandbox has no `lint` command), no CBK-0568. B1 fixed. |
| B. `unit` needs `lint` plus `"!lint"` | CBK-0568, exit 2, from `check`, `plan` and `run`, two diagnostics (the repository's `unit` line 6 and the layer's `done` line 19, with its layer). Merge-created problem still reported. |
| C. self need `unit` needs `unit` | CBK-0569, exit 2, all commands. |
| E. `unit` needs `done` (cycle with the layer's `done`) | CBK-0570, one error per step of the cycle with its line and layer, exit 2. |
| F. id `a b`; G. gate with no needs; H. empty target; I. unknown need; J. `matrix` | CBK-0566, 0571, 0572, 0568, CBK-0102 (unknown key, valid keys listed), all exit 2. |
| L. new workflow `mine` with a 2-cycle, with `extends` | CBK-0570 twice with lines, exit 2. |
| D. duplicate id in its own list (workflow also in the layer) | exit 0: B3. |
| K. table id equal to a string of the same text (workflow also in the layer) | exit 0: B3. |

B2: `docs/run.md` no longer says "Ordering between steps ... not supported"; the remaining sentence names `matrix`, `when` and the other forms. Fixed.

Side effect stated by the coder: `codebase check --contract` reads one text and, for a text with `extends`, no longer reports workflow problems at all (checked: exit 0 on the texts of B, C, D, an empty `steps = []`, a workflow named like a task). I judge it not blocking: no milestone line names `--contract`; J1 names `check`, `plan`, `run`, `exec`, all of which load and merge; DEC-0057 rule 8 says `codebase check` reports the cycle "without the workspace", which holds; `docs/cli.md:14` already says `check --contract` "does not merge the layers". It does make B3 matter more, since after the fix nothing but the merge looks at these texts. A line in `docs/cli.md` or `docs/plan.md` saying that `--contract` skips workflow problems for a text with `extends` is a notebook candidate.

## Commands (my own run, no CI, as ordered by the coordinator)

On 8d8350d, own `CARGO_TARGET_DIR` outside the repository (removed afterwards), worktree clean after:
- `cargo fmt --all --check`: exit 0 (2 s).
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0 (31 s).
- `cargo nextest run --workspace --locked`: 1506 tests run, 1506 passed, 10 skipped; 127.7 s of test time (190 s with the build). No `observe check` flake seen.
- `cargo xtask shop --check`: exit 0. `cargo deny check`: advisories, bans, licenses, sources ok. `cargo xtask lint-selftest`: passed. `codebase check` on this repository: 0 errors, 0 warnings, 1 info, 16 rules.
- Mission tests by name, 5 rounds in a row, `cargo nextest run -p codebase-contract --test steps -p codebase-plan --test steps -p codebase-run --test steps -p codebase --test plan_steps --test run_steps --test run_steps_modes --test run_workflow --test run_env`: 65 passed, 0 failed, 5 of 5. Test time 1.25, 1.15, 1.17, 1.18, 1.24 s (wall 1.74, 1.66, 1.73, 1.67, 1.76 s).

(The CI of GitHub was not used: owner's decision of today.)

## Milestone table

| Id | Covering check (read) | Result |
| --- | --- | --- |
| J1 | `crates/codebase-contract/tests/steps.rs`, `crates/codebase/tests/plan_steps.rs` incl. the new `a_repository_text_may_need_a_step_only_its_layer_defines` (names a step only the layer defines, then `"!lint"` still gives CBK-0568, exit 2) | B3: the line "two tables with one id in one text" is false across `extends`; no check covers it. The rest holds. |
| J2 | unchanged from round 1 | covered |
| J3 | `crates/codebase-run/tests/steps.rs`: the four new tests (Ctrl-C, fail-fast, retry then pass, timeout) and the property test, now 1 to 3 jobs, stop/continue/fail-fast, retries, timeouts, flaky, up to two Ctrl-C | covered; the gaps of round 1 are closed (see mutations) |
| J4 | `run_steps.rs`, `run_steps_modes.rs`, `run_workflow.rs` (`continue_and_fail_fast_act_on_the_tasks_of_steps`, `a_task_of_a_step_with_needs_keeps_the_strict_environment`) | covered |
| J5 | docs | B2 fixed; plan, run, cli, observe say what G1 to G4 say, with the two notebook points of round 1 (`"!x"` removes only a string; a task in no step is not held by barriers) now written |

## Can the new J3 oracle fail?

Scratch worktree of 8d8350d with its own target dir (removed), two mutations of `crates/codebase-run/src/schedule.rs`:
1. the barrier ignored in `is_ready` (`... == Some(&Status::Open) || true`): `a_thousand_random_plans_obey_the_oracle_and_are_deterministic` fails at once (`seed 4 Stop jobs 2: task 0 started behind step 1`), and `a_task_behind_a_failed_step_is_blocked_and_names_the_step` and `a_timeout_makes_its_step_timed_out_and_blocks_what_waits_for_it` fail too.
2. swap the `Failed` and `TimedOut` tests in `state_of_tasks` (the coder's own mutation): the property test fails with `seed 66 Continue jobs 1: step 0 is TimedOut (flaky false), wanted Failure (flaky false)`.
Both failures name a seed and the message. Reverted (the scratch tree is gone).

## Scope and byte identity

- `git diff 5c019fe 8d8350d`: `crates/codebase-contract/src/validate.rs` (7 lines), the tests (`crates/codebase-run/tests/steps.rs`, `crates/codebase/tests/plan_steps.rs`, `run_workflow.rs`), `docs/plan.md`, `docs/run.md`, `work/` (the mission Log, fix-round-1.md, NB-0098, the review). All inside `touches`; no decision or mission contract edited (the mission file changed only in its Log and status line); no `Cargo.toml`/`Cargo.lock`, no `examples/`, no schema change, no library code outside `validate.rs`.
- `run_workflow.rs`: the strict-environment canary became a helper used by the old test and the new one; I read the diff, same assertions, only setup moved.
- Byte identity: old binary (fc9c293, scratch worktree, own target dir) against the new one, 146 comparisons of stdout, stderr and exit code: 80 on `examples/shop`, `examples/shop-rust` and this repository (`plan <name>` text, JSON, `--affected --base HEAD`, a missing target, for every workflow and task found; `check`, `check --contract`, `plan`, `plan --format json`), and 66 on every older `tests/fixtures/plan/*`: 0 differences.

## Notebook candidates (non-blocking)

1. Say in `docs/cli.md` that `check --contract` does not look at workflow problems of a text with `extends` (after B3 is fixed, only the per-text rules will remain there).
2. The review round 1 note that `plan_steps.rs` does not compile on the old code is unchanged; the fix commit c61aed9 committed its test failing first, as the coder says (checked in the log order).
