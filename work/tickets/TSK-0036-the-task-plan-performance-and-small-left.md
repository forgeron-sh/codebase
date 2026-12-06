+++
id = "TSK-0036"
title = "The task plan: performance and small leftovers"
status = "triage"
priority = ""
source = "NB-0036 (archive/notebook/NB-0036-the-task-plan-performance-and-small-left.md)"
closed_by = ""
+++

From the review of MIS-0025. After the fix round a chain of 10 000 tasks takes 0.44 s and one of 50 000 takes 13.0 s, of which about 11.9 s is `codebase check --contract` alone and 10.6 s of the 5 000-project case is `codebase workspace` alone: the contract parse and the model assembly (`codebase-contract`, `codebase-model`) are the next cost. `cycles` computes the closure of every node of a closure and `cycle_from` runs once per task that only needs a cycle: an SCC pass (Tarjan) would replace both (a cycle among 5 000 tasks takes 12.7 s and prints 5 005 lines). A project directory containing `#` gives the ambiguous id `packages/a#b#t` that `project#name` cannot address. Clap usage errors and "not a repository" exit 2, the code of an invalid contract. A misplaced or repeated `"!replace"` is kept as a literal input without a warning (documented in `docs/plan.md`). An exact override key now matches by id first and returns that one project (before, it could match one by id and another by alias).
