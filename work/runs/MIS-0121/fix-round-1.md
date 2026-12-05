# MIS-0121 fix round 1

Blocking finding B1 of the review: under `OnFailure::Continue` with one slot, a task that needs a service that holds the slot is failed by `fail_stuck`, but nothing then stopped the service, so `run()` waited for ever on a service nobody needed.

Check first: `continue_with_one_slot_fails_the_dependant_and_stops_the_service` in `crates/codebase-run/tests/services.rs` (dependant `Failed`, service `Stopped`, exit 1). It hangs without the fix.

Fix: `Scheduler::run` calls `stop_idle_services` again right after `fail_stuck` (`crates/codebase-run/src/schedule.rs`). `cargo test -p codebase-run` passes.
