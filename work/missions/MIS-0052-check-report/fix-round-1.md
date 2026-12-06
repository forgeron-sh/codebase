# MIS-0052 fix round 1 (coder)

Merged `claude/optimistic-ptolemy-frzxhv` first (review.md read). Tests first, each failing before the code.

## B1. A gate named a placeholder word while a step it needs was running
- Test first (commit "test(run): a step ends after the steps it needs ..."): `codebase-run/tests/steps.rs` `check_events` now requires every step that was not skipped when the plan was made to be announced after all the steps it needs (it only asked this of steps with no task), which the 1000-seed test runs on random plans; `codebase/tests/run_checks.rs` `a_step_is_said_to_end_after_the_steps_it_needs_and_a_gate_names_their_real_word` is the reviewer's repro (t0 exit 3, t3 sleep, t2, gate). Both failed on the old code (the CLI one with `failing: s0 cancelled` on stderr, the 1000-seed test with a step ended before a step it needs).
- Fix: `Scheduler::announce_steps` announces a step with tasks only once the steps it needs have been announced too, as a gate already was. A step skipped when the plan was made still ends at once. The culprit of a gate is now always read from steps that have ended, so the transition lines, the live frame and the final block agree.
- N9: the property test of the scheduler's events (1000 seeds) now carries this order; I did not add a second random-plan test of the binary's tracker.

## B2 and N11
- `docs/run.md`: the sentence on fields that change names `title` (its phrase holds a rounded duration); the synopsis on line 3 lists `--plain`, `--report-md`, `--checks`.

## N3 (done)
- Test first: `a_file_without_a_final_newline_does_not_get_the_heading_glued_to_its_last_line` (failed: `# earlier### ci`). `append_markdown` writes a newline first when the file does not end with one; documented in `docs/run.md`.

## N2 (not done, for the notebook)
- Making `--checks github` interruptible needs the interrupt flag passed into the blocking client and a total deadline for the posting: not small (touches `codebase-github` request loop and the run wiring). Left for the notebook.

## Gate (own run, debug)
fmt, clippy workspace all-targets `-D warnings`, nextest workspace, `cargo xtask shop --check`, `codebase check`, `cargo deny check`, `cargo xtask lint-selftest`: see the hand-back for the results. The new and changed tests ran 3 times in a row (41 passed each time).
