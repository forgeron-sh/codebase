+++
id = ""
type = "DEF"
title = "Broker tests slots and leftovers fail now and then when the whole workspace runs at once"
status = "triage"
priority = "low"
source = "MIS-0100"
closed_by = ""
+++

## What

In two runs of `cargo test --workspace --no-fail-fast` on this branch, one broker test failed each time and a different one: `slots::the_holder_file_tells_pid_task_and_time_and_is_ignored_when_its_lock_is_free` (the first run, "a released slot has a holder") and `leftovers::a_slot_file_swapped_between_check_and_open_is_never_locked` (the third). `cargo test -p codebase-broker` alone passes. The mission touches nothing of the broker, so this looks like a timing assumption under load.

## Where

`crates/codebase-broker/tests/slots.rs` (line 339), `crates/codebase-broker/tests/leftovers.rs`.
