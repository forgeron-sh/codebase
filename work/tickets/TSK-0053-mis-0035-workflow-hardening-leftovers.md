+++
id = "TSK-0053"
title = "MIS-0035 leftovers: the other loader of the merged contract, the half of K2 Windows does not see, the timing bound"
status = "triage"
priority = ""
source = "NB-0053 (archive/notebook/NB-0053-mis-0035-workflow-hardening-leftovers.md)"
closed_by = ""
+++

From MIS-0035 (the coder, `crates/codebase/src/check.rs`, `crates/codebase-plan/src/sources.rs`, `crates/codebase/tests/run_workflow.rs`).

- The workflow problems of the merged contract (CBK-0539) are now refused where `check.rs` loads the contract (`load_contract_with_fragments`), which `check`, `commit-msg`, `plan` and `run` share. The tool commands load it another way (`tool_common::load_contract`, `extends::resolve`): `tool add`, `tool check`, `setup`, `exec` and the `tool_bins` step of `run` do not refuse such a problem, while they refuse it inside one text (their `parse` validates it). `run` meets the check first, so it is covered; the tool commands are outside the touches of MIS-0035. Routing them through the same check would make the four of them exit 2 on a contract they accept today. **fixed (MIS-0036)**: `the_tool_commands_refuse_a_workflow_problem_of_the_merged_contract` (`crates/codebase/tests/tool_workflow.rs`).
- Since `plan` and `run` meet the merged problem while loading, the call to `workflow_errors` inside `codebase_plan::plan` is no longer reached from the command line; it stays for the library (`crates/codebase-plan/tests/workflow.rs` uses it), the same function, no second implementation. **obsolete**: a description of the code, nothing to fix.
- K2's test (`the_other_tasks_of_a_workflow_keep_the_strict_environment`) proves the negative half (no canary in the other tasks) on the three systems, and the positive half (the canary reaches `codebase check`) on Unix only, through a `git` shim on the PATH; Windows has no shim of that kind in the tests. The negative half fails under the mutation that gives every task the environment `codebase run` received (checked by hand on Linux, not in CI). Still open: Windows has no `git` shim in the tests.
- The 10 000-step test's time bound (60 s) is a guard against an explosion, not a check of the fix: before MIS-0035 the same test took about 1.2 s in a debug build on Linux. Its line assertions are what failed before. **obsolete**: a description of the test, nothing to fix.
- Merging two texts that state the same workflow drops a step of the overlay already in the base (`merge_arrays`, union without repeats), so a step repeated across a layer and the repository appears once in the merged contract, where its line is that of the last text holding it. A step repeated inside one text is kept, and each occurrence points at its own entry. **fixed (MIS-0036)**: `Sources::steps` replays the merge, `a_step_repeated_in_a_layer_and_in_a_later_layer_points_at_the_entry_it_comes_from` (`crates/codebase-plan/tests/workflow.rs`).
