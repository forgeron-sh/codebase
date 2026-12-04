+++
id = "DEC-0057"
title = "Workflow steps form a graph: a step is a string or a table with an `id`, `needs` orders steps, a step with no targets is a gate"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0012", "MIS-0050", "MIS-0051", "MIS-0052", "MIS-0053", "design/06", "design/02"]
+++

## Context

Today a workflow is `[workflows.<name>] steps = ["codebase:check", "fmt", "clippy", "test"]` (`design/02`, MIS-0033): a list of targets planned as one graph, with no order between steps beyond the `needs` of their tasks. `design/06` §14 sketches another form, a list of tables (`{ run = "check" }`) where each step comes after the one before it. The owner wants steps that declare `needs` between them: fmt, clippy and the tests run together, and a final gate waits for all of them, the way required checks gate a pull request. The scheduler already runs tasks in parallel through their `needs`; what is missing is an order between groups of tasks, and a name and a state for each group.

## Options

a. **`design/06` §14 as written**: a list of tables, each step after the previous one. Simple, but it serialises what the owner wants in parallel, and it changes the meaning of every existing list of strings (today they run together).
b. **Explicit `needs` between steps, no order from the list.** A step stays a string (today's meaning, unchanged) or becomes a table with an `id` and `needs`. A step with no targets is a gate.
c. **A separate graph language** (GitHub Actions `jobs` with `needs`, `if`, outputs). It grows the CI language that `design/06` §14 refuses ("a task runner that grows a CI language becomes a worse GitHub Actions").

## Choice

Option b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **Syntax.** An entry of `steps` is a string or a table. In TOML both may be mixed in one array (`steps = ["codebase:check", { id = "fmt" }]`), or written as an array of tables (`[[workflows.check.steps]]`) when every entry is a table. A table has:
   - `id`: required; 1 to 64 characters, ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit;
   - `targets`: the targets of the step, each read as `codebase plan` reads a target (`name`, `project#name`, `selector#name`) or a built-in (`codebase:check`); absent means `[id]`; `targets = []` makes the step a **gate**;
   - `needs`: the ids of steps of the same workflow that must succeed before any task of this step starts;
   - `matrix` and `when`: DEC-0058.
   Any other key is a contract error, as everywhere in the contract.
2. **Identity.** A string step's id is its text (`"fmt"`, `"app#test"`, `"codebase:check"`). Ids are unique in the merged workflow; a string written twice is one step (the rule of today); a table whose id equals another step's id of the same text is an error. `needs` names ids, `codebase:check` included.
3. **What a step selects.** The tasks of a step are the tasks its targets select, as today. The tasks they need through `needs` of tasks are planned and run, as today, and belong to the step only when its targets select them. A task selected by two steps is one task of the plan, belonging to both.
4. **What `needs` between steps means.** When step S needs step T, no task of S starts before every task of T has ended and T has **succeeded** (below). The position in the list orders nothing: a workflow of strings without `needs` runs exactly as today. In the plan and the scheduler, a step is a node with no process (a barrier): each task of S waits for the barrier of T, which waits for the tasks of T. No edge is drawn from every task of T to every task of S.
5. **A gate** (`targets = []`) has no task and no process; it must have `needs` (a gate that needs nothing is a contract error). Its state follows the rule of 6 from its needs alone.
6. **States of a step.** Once the run has ended, a step is exactly one of these, the first that applies in the order `cancelled`, `failure`, `timed_out`, `skipped`, `success`:
   - `success`: every task of it ended `ok` or `flaky` (it then says `flaky`), or it is a gate whose needed steps all count as passed;
   - `failure`: a task of it failed, or a gate one of whose needed steps does not count as passed;
   - `timed_out`: a task of it timed out and none failed otherwise;
   - `cancelled`: the run was interrupted (Ctrl-C) before it ended;
   - `skipped`, with a reason: `when` is false, no task of it is affected (`--affected`), its matrix instance is for another platform (DEC-0058), **blocked** (a needed step does not count as passed, or a task of it did not start because a task it needs, outside the step, failed), or **after failure** (the run stopped starting tasks after a failure elsewhere, the default without `--continue`).
   A needed step **counts as passed** when it is `success`, or `skipped` because of `when`, `--affected` or the platform. Blocked and after-failure skips do not count as passed. So a step skipped by `when` or not affected lets its dependants run and lets a gate pass, as a skipped required check does on GitHub; a blocked step, a failure, a timeout or a cancellation stops them.
7. **Failures and options.** The existing rules of the run apply to the tasks of every step: by default no new task starts after a failure; `--continue` runs every task that depends on no failure, through tasks or steps; `--fail-fast` terminates the running tasks. The exit code is the run's (`docs/run.md`), unchanged: by 6 a step or a gate fails only when a task failed or timed out, or the run was interrupted, which already sets the exit code.
8. **Cycles.** A cycle among steps (`needs`), or through tasks and steps together (a task of T needs a task of S while S needs T), is refused before anything runs, with one line per step or task, the entry that makes it need the next, and where that entry is written. A cycle among the `needs` of steps is a contract problem that `codebase check` reports without the workspace; a cycle through tasks is a plan error, as today.
9. **Layers.** Across `extends`, steps are merged by id, in the order of first appearance: a later text's step with an id already listed replaces that step whole (a table is not merged key by key); a string listed again is a no-op, as today. Each step keeps the provenance of the text it comes from.
10. **Outputs.** `codebase-plan/1` and `codebase-run/1` gain optional `steps` fields, absent when no target is a workflow, so that every existing golden stays byte-identical; `schema/codebase-1.json` gains the table form. The rendering of steps as checks is DEC-0059.
11. **Not in this form**: nesting of workflows (still refused), conditions on the outcome of another step (`if: failure()`), `continue-on-error`, outputs passed between steps, ordering by list position, approval steps, secrets.

## Consequences

- A workflow of strings keeps its meaning, its plan and its run, byte for byte.
- The rust layer's `check` workflow becomes `codebase:check`, `fmt`, `clippy`, `test` and a gate that needs all four (MIS-0053).
- The scheduler of `codebase-run` gains nodes with no process; they take no slot, no class and no time.
- `design/06` §14's `{ run = "..." }` is not used: `run` is a task's command line in the contract, and a step names targets, so the key is `targets`.

## Revisit

When a repository needs an order that `needs` between steps cannot say, or a step that runs only when another failed.
