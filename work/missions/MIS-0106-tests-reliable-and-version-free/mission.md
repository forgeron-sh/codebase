+++
id = "MIS-0106"
title = "The broker tests pass under load, and no test writes a layer's version by hand"
status = "running"
delivery = "DLV-0015"
decided = []
closes = ["DEF-0001", "TSK-0135"]
context = ["work/tickets/DEF-0001-broker-tests-flaky-under-load.md", "work/tickets/TSK-0135-tests-hardcode-layer-versions.md", "work/README.md", "work/missions/MIS-0100-engine-config-rendered/report.md", "work/missions/MIS-0098-an-engine-runs/review.md"]
touches = ["crates/codebase-broker/", "crates/codebase/tests/base_layer_update.rs", "crates/codebase/tests/rust_layer_update.rs", "crates/codebase/tests/update_shop.rs", "crates/codebase/tests/engine_dogfood.rs", "crates/codebase/tests/tool_cli.rs", "crates/codebase/tests/support/", "tests/fixtures/update/", "tests/golden/update/", "work/missions/MIS-0106-tests-reliable-and-version-free/"]
mode = "afk"
review = ["concurrency"]
depends_on = ["MIS-0103"]
budget = 120
+++

## Why

Each remaining mission of DLV-0015 adds an engine. It bumps a layer, so it edits the tests that name the layers' versions (TSK-0135), and it runs the whole suite, where the broker tests fail by chance under load (DEF-0001). Both cost MIS-0098 and MIS-0100 time: a failed review, edits to four test files, and full runs repeated to tell a regression from a flaky failure. Fixing them first speeds up MIS-0101, MIS-0105, MIS-0104 and MIS-0102.

## Goal

1. **DEF-0001.** Find why `slots::the_holder_file_tells_pid_task_and_time_and_is_ignored_when_its_lock_is_free` and `leftovers::a_slot_file_swapped_between_check_and_open_is_never_locked` fail when the whole workspace runs at once. The report states the cause, with the evidence. Then fix it at the cause: a timing assumption in the test, or a real race in the broker. Every test keeps checking the same property.
2. **TSK-0135.** Tests that assert a layer's version read it from `layers/<name>/layer.toml` of the tree instead of a literal. The next minor version is computed where a change set needs it. The `shop-v2` change set of `tests/fixtures/update/` no longer needs a hand edit when a layer moves. If a fixture must keep a literal version because it describes a past release, that is fine: say which ones in the report.

## Out of scope

- Changing what any test asserts beyond the two items above.
- Disabling, ignoring, retrying or quarantining a test, and raising a timeout without a cause. None of these is a fix.
- Bumping a layer.
- Other flaky tests found on the way: write a ticket in triage.

## Acceptance

- [ ] `cargo nextest run -p codebase-broker` passes 20 times in a row under load, with the report giving the command and the load used (for example the whole workspace running with `--test-threads` at twice the cores). Before the fix, the same procedure makes at least one failure, quoted in the report. If the failure cannot be reproduced at all, stop as below.
- [ ] Simulate a bump in a scratch copy: change the version of `layers/base/layer.toml` and `layers/rust/layer.toml` and add their CHANGELOG entries. Then `cargo nextest run -p codebase --test base_layer_update --test rust_layer_update --test update_shop --test engine_dogfood --test tool_cli` passes with no edit to those tests. The report gives the commands.
- [ ] `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `python3 .nanofactory/check.py` pass.
- [ ] DEF-0001 and TSK-0135 are `done`, with `closed_by = "MIS-0106"`.

## Riskiest invariant

No test is made weaker: each test fixed for timing still fails when the property it checks is broken (show one such check in the report).

## Stop when

Done: the acceptance holds, the report has its front matter, and the status is `review`.

Stop early, with `problem` and what was tried, when:
- the broker failure cannot be reproduced after 30 minutes of trying;
- the cause is a real race in the broker whose fix changes the broker's behaviour, not only its tests. Set `human` instead, with the race described (METHOD §6.2).
- the budget is spent.
