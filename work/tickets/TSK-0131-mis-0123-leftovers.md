+++
id = "TSK-0131"
title = "MIS-0123 leftovers: the run JSON has no interactive field, the code lives in the codebase crate, grandchildren of an interactive task, the live block is not redrawn"
status = "triage"
priority = ""
source = "NB-0131 (archive/notebook/NB-0131-mis-0123-leftovers.md)"
closed_by = ""
+++

- N1. The contract says the run JSON "says `interactive = true` and that there is no log". The JSON has no log field for any task, and an `interactive` field needs `codebase-run` (`document.rs`, `schema/codebase-run-1.json`), which is outside the mission's `touches`. Nothing was added; add the field if a consumer needs it.
- N2. `CBK-0690` is a constant of `crates/codebase/src/run/prepare.rs`, not of `codebase_run::codes` (outside `touches`). The "every code is described once" test for it is in `crates/codebase/tests/run_interactive.rs`; `codebase-run/tests/codes.rs` knows only the codes of the crate. Moving the constant to `codebase_run::codes` (`INTERACTIVE_ALL`) is a small follow-up.
- N3. An interactive task runs in the terminal's group, so Codebase signals its process id only. A child of the task that is not the task itself is not stopped by Codebase (the old rule "kill what is left of the group when the first process exits" is skipped for it). `docs/run.md` says the task should end its own children.
- N4. After an interactive task the live block of steps is gone for the rest of the run (`Output::end_panel` is for good); the lines of the tasks that follow are printed plain. A redrawable panel needs a change of `output.rs`.
- N5. An interactive and persistent task is run as one ordinary exclusive task (it lasts until it ends or Ctrl-C; a clean exit is a pass). Its `ready_when` is ignored, and `codebase-run`'s service logic (held, readiness, "ended by itself") is not used for it. DEC-0080 section 6 and section 1 do not say which wins; the contract of MIS-0123 says "runs until it ends or Ctrl-C".
- N6. After a Ctrl-C an interactive task gets no second signal until `--kill-grace` has passed, then a `SIGTERM` (for an interrupt that did not come from the terminal). A second Ctrl-C kills at once, as for any task. The contract said "the termination request after a Ctrl-C goes to the child's pid"; sending it at once would cut the cleanup of a task that handles the SIGINT it got from the terminal.
