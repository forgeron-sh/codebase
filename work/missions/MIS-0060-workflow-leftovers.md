+++
id = "MIS-0060"
title = "Workflow leftovers of INI-0012: a CEL expression cannot abort the process, a workflow of strings is published as checks, the small step rules, the notebook reconciled"
initiative = "INI-0012"
status = "done"
depends_on = []
decided = ["DEC-0049", "DEC-0057", "DEC-0058", "DEC-0059", "DEC-0039", "DEC-0065"]
touches = ["crates/codebase-rules/src/", "crates/codebase-rules/tests/", "crates/codebase-model/src/", "crates/codebase-contract/", "crates/codebase-plan/", "crates/codebase-report/", "crates/codebase-github/", "crates/codebase/src/main.rs", "crates/codebase/src/check.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/run/", "crates/codebase/tests/", "tests/fixtures/", "tests/expect/", "docs/plan.md", "docs/run.md", "docs/ci.md", "docs/cli.md", "Cargo.lock", "work/notebook/", "work/runs/MIS-0060/"]
risk = "T2"
needs_owner = []
+++

## Objective

Close what INI-0012 (done) left open in the notebook on workflows. A `when` or a level-2 rule cannot abort the process any more, whatever its text: an expression too long or too deep is a contract error with its code, before it is parsed. The `when` evaluations of one plan have a total bound. A workflow written as a list of strings is published as checks by `--report-md` and `--checks github`, while its terminal output, plan and run JSON stay byte for byte what they are. `--checks github` can be interrupted and has a total deadline. The small step rules the reviews found are settled. Every open workflow note (NB-0051, NB-0052, NB-0053, NB-0056, NB-0057, NB-0099 to NB-0103) says, point by point, what is fixed, by which mission, and what stays open.

## Why

The owner asked on 2026-12-05 to clear what remains of the workflow work before moving on. NB-0101 N1 is the one serious finding: `when` is evaluated on every `plan` and `run`, with layers fetched from remote sources, and 80 nested parentheses give a stack overflow (exit 134), 34 chained `['a'].map(s, s + s)` a 2 GB allocation failure. NB-0102 N12: a repository whose `check` workflow is a list of strings (every repository made before `rust` 1.3.0, and any written by hand) gets nothing from `--report-md` and `--checks github`, which the generated `check.yml` passes. T2: the fix bounds what a remote layer can make the binary do, and it posts to GitHub.

## Constraints

### K1. The bounds of a CEL expression

- In `codebase-rules`, before `Program::compile`, one function used by both `expr::compile` (level-2 rules) and `when::compile`: the text is refused when it is longer than a byte bound, or when its nesting depth (parentheses, brackets, braces and receiver chains of calls, `a.map(...).map(...)` counting one level per call) is over a depth bound. Both bounds are constants of `codebase-rules`, named in `docs/plan.md` (for `when`) and in the `codebase check` section of `docs/cli.md` (for level-2 rules; `design/03` is not edited). The byte bound is at least 4096 and holds every expression in `layers/`, `examples/` and `tests/fixtures/` today; the depth bound is chosen so that the chained `map` of NB-0101 at the bound ends within the deadline with a result or a finding, never an abort (measure it on a release build and write the number in the report).
- The refusal is a contract error, found by `codebase check` and the shared loader (exit 2), with the existing syntax codes: CBK-0303 for a rule, the `when` syntax code (`codebase_model::contract::codes::WHEN_SYNTAX`) for a `when`. The message says which bound and its value. No new code.
- The `when` evaluations of one plan stop at the first error of a step (its other instances are not evaluated: one error per step), and all `when` evaluations of a plan share a total deadline (a constant, at most 10 s, named in `docs/plan.md`), past which the plan stops with CBK-0364 and the step it was evaluating.
- `docs/plan.md` says that the per-evaluation deadline does not bound one allocation, and that the depth and length bounds are what does. DEC-0049 is not edited (a decision): the sentence for its revisit goes to the notebook.

### K2. A workflow of strings, published as checks

- When a target is a workflow whose steps are all strings, `--report-md <file>` and `--checks github` report one check per string step, named `<workflow> / <step text>`, whose tasks are the tasks that string selects in the plan, and whose state is derived from them with the rules of DEC-0057 and DEC-0059 (a step with a failed task is `failure`, with a timed out task `timed_out`, all skipped as not affected `skipped: not affected`, and so on). A task selected by two strings belongs to both checks. The same rules as a graph workflow apply: escaping, the size limit, 50 check runs at most, never a line of task output.
- Without those two flags nothing changes for such a workflow: the terminal output (no live block, no final block), the plan JSON and text, the run JSON (no `steps`) are byte-identical to today, as DEC-0057 requires. Every existing golden of `tests/expect/` stays unchanged.
- Where the step-to-task mapping comes from (the plan's internal data, the merged contract) is the coder's choice, as long as the plan's output does not change and there is one function that maps a string step to its tasks, shared with how the plan selects them.
- The note printed today when `--checks github` has no workflow with steps (`crates/codebase/src/run/checks.rs`) now prints only when no target is a workflow at all; `docs/run.md`, `docs/ci.md` and `docs/plan.md` drop or change every sentence that says a workflow of strings is not reported as checks.

### K3. `--report-md` and `--checks github` on the edges

- `--report-md /dev/null` (and any file whose last-byte read hits the end) writes without a warning (NB-0102 N10). A write-only file is accepted: the last-byte read uses a separate read-only open whose failure is ignored, so the text in `docs/run.md` on what is read stays true (N11).
- `CODEBASE_TEST_REPORT_MD_LIMIT` below the size of the heading still writes the heading and a "more checks not shown" row, never an empty file (N6).
- `--checks github` checks the run's interrupt flag between two requests and between two retries, and the whole posting has a total deadline (a constant, at most 60 s, named in `docs/ci.md`); past either, the rest is not posted, one `codebase:` warning with a code says how many were posted, and the exit code does not change (N2). A new code only if no existing CI reporting code fits, then from CBK-0554 to CBK-0558; past those, stop.

### K4. The small step rules

- A `platform` axis value that is an alias `--platform` accepts (`linux-x64`, `linux-arm64`) matches the machine's id as `--platform` reads it, so its instance is not always skipped (NB-0101 N5). The plan shows the value as written.
- A step with a `matrix` whose targets include the built-in `codebase:check` is a contract error (exit 2), with a new code from CBK-0554 to CBK-0558 (NB-0101 N9): a built-in is planned once and a matrix over it means nothing.
- `env.NAME` on a declared name that is not set (CBK-0362) says `declared but not set: use has(env.NAME)` in its message (NB-0101 N4).
- `codebase check --contract` on a text with `extends` still reports "`codebase:x` is no built-in" for that text, since that rule depends on the text alone (NB-0099 point 1).
- `codebase run codebase:check` on the command line stays refused (NB-0051, built-ins are steps only): unchanged, `docs/cli.md` says it in one sentence if it does not already.

### K5. The notebook

- For each of NB-0051, NB-0052, NB-0053, NB-0056, NB-0057, NB-0099, NB-0101, NB-0102, NB-0103: each point is marked in the note `fixed (MIS-nnnn)`, `obsolete` (with the reason in a few words) or left as it is when still open. A point is `fixed` only with a test or a line of code named; one checked by hand says so. Notes NB-0099 to NB-0103 get the front matter of `work/notebook/README.md` (`id`, `title`, `status`). A note whose every point is fixed or obsolete gets `status = "fixed"` (or `"obsolete"` when none was fixed); else it stays `open`. Nothing of a note is deleted (README: notes are never deleted, only added to).
- NB-0100 is a measured proposal, not a list of leftovers: it gets front matter with `status = "open"` and one line saying DEC-0065 kept option A.
- The mission's own leftovers go to a new note `NB-0112-mis-0060-leftovers.md` (with the sentence for DEC-0049's revisit).

### Common

`AGENTS.md` (no `unsafe`, no `unwrap`, `expect`, `panic` or indexing in library code, no new dependency without an exact pin, none GPL), DEC-0039 (each new code described once in the docs, checked by the existing codes checks). Windows must not regress. The method of DEC-0065: targeted commands locally, the gate once in CI.

## Out of scope

Left open in the notebook: the live block's width and height (NB-0102 N1, N4), the quadratic tracker and step-line search (NB-0102 N5, NB-0052), Markdown escaping of `&`, `#`, `~`, `@` (NB-0102 N3), the wording of DEC-0059 under `--fail-fast` (N9), the skipped-step-after-failure wording (NB-0101 N3), `"!unit"` on a table step (NB-0101 N8, NB-0099), `codebase:check`'s environment (NB-0051), `codebase update` comparing printed arrays (NB-0103 N3) and the CI-file points of NB-0103 (N5 to N9), the version-source points of NB-0057. Any change to the plan or run JSON schemas. Editing a decision.

## Context

DEC-0049 (the CEL engine, its budget and deadline), DEC-0057 (steps, byte identity of workflows of strings), DEC-0058 (`matrix`, `when`), DEC-0059 (the check report); `work/notebook/` NB-0051, NB-0052, NB-0053, NB-0056, NB-0057, NB-0099 to NB-0103; `work/runs/MIS-0051/review.md`, `work/runs/MIS-0052/review.md`; `crates/codebase-rules/src/expr.rs`, `when.rs`, `codes.rs`; `crates/codebase-plan/src/graph.rs`, `graph/instances.rs`, `checks.rs`; `crates/codebase-report/src/steps.rs`; `crates/codebase/src/run/checks.rs`, `reports.rs`, `steps.rs`; `crates/codebase-github/src/lib.rs`; `crates/codebase/src/check.rs`; `docs/plan.md` ("Workflows"), `docs/run.md`, `docs/ci.md`, `docs/cli.md`.

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | No CEL text aborts the process | New tests in `crates/codebase-rules/tests/` and `crates/codebase/tests/`: 80 nested parentheses, 100 nested `[`, 34 chained `['a'].map(s, s + s)`, and a text one byte over the length bound, each as a `when` and as a level-2 rule, give exit 2 with CBK-0303 or the `when` syntax code, never a signal: through `codebase check` for both, and through `codebase plan` for the `when` (fail before: the first three abort). The chained `map` at exactly the depth bound ends within the deadline. Every expression of `layers/`, `examples/` and `tests/fixtures/` still compiles (a test that walks them). |
| J2 | The `when` of one plan is bounded in total | A test with a step of 256 instances whose `when` fails gives one error for that step, not 256; a test with a total-deadline constant lowered through a test hook (or the crate API) stops with CBK-0364. |
| J3 | A workflow of strings is published as checks, and only when asked | `crates/codebase/tests/`: a workflow `check = ["fmt", "lint", "test"]` with `lint` failing writes, with `--report-md`, a table of three checks with `failure` on `lint`; `--checks github` against the fake server of `crates/codebase/tests/run_checks_github.rs` posts three check runs with those conclusions; without the flags, stdout, stderr (with the durations masked as the existing tests mask them) and the run JSON equal those of the binary before the change (a stored golden of today's output, so the test does not compare the new binary with itself, NB-0102 N7). All existing goldens unchanged. |
| J4 | The edges of the two outputs | `--report-md /dev/null` (Unix) prints no warning; a write-only file gets the table; the low limit writes the heading and the "not shown" row; `--checks github` against a fake server that never answers stops at the total deadline (lowered in the test) with one warning and the run's exit code; an interrupt during posting stops it. Fail before for the first three and the deadline. |
| J5 | The small step rules | Tests: a `platform = ["linux-x64"]` instance runs on a Linux x64 runner (and is skipped elsewhere); a matrix over `codebase:check` is exit 2 with its code; the unset declared `env` message holds the `has(...)` hint; `check --contract` on a text with `extends` and `codebase:x` reports it. |
| J6 | The notebook says what is left | Each note of K5 has front matter and a status; every point is marked or untouched with reason; the reviewer samples three `fixed` marks and finds the named test or line. `NB-0112` exists. |

## Stop when

- A milestone needs a file outside `touches`: stop, `blocked`, name the file in the Log.
- A bound of K1 refuses an expression of `layers/`, `examples/` or `tests/fixtures/`: stop, record the expression and its length or depth.
- Keeping a workflow of strings byte-identical without the flags is not possible with K2's design (an existing golden would change): stop, record which golden and why.
- More new codes are needed than CBK-0554 to CBK-0558: stop, record them.

## Log

- 2026-12-05, orchestrator: contract written for the owner's request of 2026-12-05 (clear the open workflow notes of INI-0012), lint of `work/prompts/contract.md` passed (touches per milestone, commands and test files exist or are created here, every check runs on the branch, no owner input, one crate family of the workflow path, decisions agree). Six milestones, over the lint's "about four": J5 and J6 are small and J6 is notes only, and the owner asked for one mission that clears the notes; if the coder's session runs short, J6 may be left to the bookkeeping of the thread, said in the report. Status `ready`.
- 2026-12-05, coder: started on `claude/project-thread-gaqdd1` from 882d32a (draft PR #64). No spike. Status `running`.
- 2026-12-05, coder: J1 to J6 done, report in `work/runs/MIS-0060/report.md`. One new code (CBK-0554); bounds 8192 bytes and depth 32. Status `review`.
- 2026-12-05, orchestrator: coder (Sonnet) and one fresh reviewer (Sonnet) per DEC-0065; review valid, no blocking finding, no fix round (`work/runs/MIS-0060/review.md`). CI `check` green on 4d12f1b. Status `done`. Leftovers in NB-0112.
