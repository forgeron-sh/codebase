+++
id = "NB-0051"
title = "MIS-0033 leftovers: codebase:check on Windows, a workflow problem of the merge, built-ins on the command line"
status = "open"
+++

From MIS-0033 (the coder, `crates/codebase/src/run/prepare.rs`, `crates/codebase-plan/src/graph.rs`).

- `codebase:check` runs under the strict environment of the run, whose PATH is the tools of the contract then the system directories of `exec --strict`. `codebase check` needs `git`. On Linux and macOS `git` is in `/usr/bin`; on Windows the strict PATH is `%SystemRoot%\System32` only, so `codebase:check` fails there with "`git` is not installed or not on the PATH" (its exit 4, the run's 1). `run_workflow` checks that it does, and `docs/run.md` says so. Making it work on Windows needs a decision: a `git` tool in the contract (no manifest exists), the directory of the `git` that `codebase run` itself uses added to the PATH of this one task (a widening of the strict environment), or `codebase check` reading the index without `git`.
- A workflow problem (CBK-0539) that only the merge of the layers of `extends` with the repository's contract shows (a workflow of one, a task of the same name in the other) is found by `codebase plan` and `codebase run` on the merged contract, with exit 1 (a plan error), not by `codebase check`, which validates each text alone and exits 2 for the same problem inside one text. The merge itself (`crates/codebase/src/extends.rs`, `check.rs`) was outside the mission's paths; checking the merged contract there would give exit 2 everywhere.
- A built-in step is a step of a workflow only: `codebase run codebase:check` on the command line is the task name `codebase:check`, which no project has (CBK-0522). The contract of MIS-0033 speaks of steps; allowing it as a target is a small change in `select_target` if wanted.
- The scheduler takes ready tasks by the length of their chain first, so `codebase:check` (a chain of one) does not always start first: a task with a longer chain behind it starts before it. Nothing orders steps (`design/02`); a repository that wants the contract check to gate the rest needs the ordering of `design/06` section 14.
