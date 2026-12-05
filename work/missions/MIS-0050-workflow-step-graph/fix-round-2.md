# MIS-0050 fix round 2 (coder)

Merged `claude/optimistic-ptolemy-frzxhv` first. No push.

## B3: fixed

`crates/codebase-contract/src/validate.rs`: `checker.workflows()` runs again for every text. For a text that has `extends`, `workflows()` skips only the problems that need the whole workflow: CBK-0568 (unknown need), CBK-0570 (cycle) and CBK-0539 (names, no steps, targets). Those are checked on the merged contract in `extends.rs`, unchanged. CBK-0566, 0567, 0569, 0571 and 0572 depend on the text alone and are reported per text again.

Test first, committed failing (`codebase lock` exited 0): `a_text_with_extends_keeps_its_own_step_rules` in `crates/codebase/tests/plan_steps.rs`: a layer-defined workflow `ci`, and a repository text with `extends` that holds two tables with one id, a table with the id of a string step of the same text (both CBK-0567), and a table that needs itself (CBK-0569); each exits 2 with its code. The B1 tests stay green.

Docs: `docs/cli.md` says `check --contract` does not merge layers, so for a text with `extends` it skips the whole-workflow problems and keeps those of the text alone; `docs/plan.md` lists the same split.

## Gate
fmt, clippy workspace `-D warnings`, `nextest --workspace --locked` (1507 passed, 10 skipped), `xtask shop --check` (0), `codebase check` (0 errors), `xtask lint-selftest` (passed), `cargo deny check` (ok). Not run: Windows, macOS. Target dirs cleaned.
