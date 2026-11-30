+++
id = "NB-0051"
title = "MIS-0033 leftovers: the environment of codebase:check, a workflow problem of the merge, built-ins on the command line"
status = "open"
+++

From MIS-0033 (the coder, `crates/codebase/src/run/prepare.rs`, `crates/codebase-plan/src/graph.rs`).

- `codebase:check` runs with the environment and PATH `codebase run` received, not the strict one of the tasks (orchestrator decision, 2026-11-30: under the strict PATH, `%SystemRoot%\System32` only, Windows has no `git`, which `codebase check` needs; CI job 142126864950). So it is the one step of a run whose environment the contract does not narrow: a variable that changes `codebase check` (a `CODEBASE_*` one, a `GIT_*` one) reaches it as it would a direct `codebase check`. Narrowing it again would need `codebase check` to find `git` another way, or a `git` tool of the contract.
- A workflow problem (CBK-0539) that only the merge of the layers of `extends` with the repository's contract shows (a workflow of one, a task of the same name in the other) is found by `codebase plan` and `codebase run` on the merged contract, with exit 1 (a plan error), not by `codebase check`, which validates each text alone and exits 2 for the same problem inside one text. The merge itself (`crates/codebase/src/extends.rs`, `check.rs`) was outside the mission's paths; checking the merged contract there would give exit 2 everywhere.
- A built-in step is a step of a workflow only: `codebase run codebase:check` on the command line is the task name `codebase:check`, which no project has (CBK-0522). The contract of MIS-0033 speaks of steps; allowing it as a target is a small change in `select_target` if wanted.
- The scheduler takes ready tasks by the length of their chain first, so `codebase:check` (a chain of one) does not always start first: a task with a longer chain behind it starts before it. Nothing orders steps (`design/02`); a repository that wants the contract check to gate the rest needs the ordering of `design/06` section 14.
