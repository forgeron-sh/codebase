# MIS-0065 report (coder)

Branch `claude/project-thread-w4u2qw` from 7738e43 (the contract). The pull request is opened by the orchestrator.

## What I built

- **K1, the CEL text.**
  - `codebase_rules::expr::compile` parses on a thread whose stack is `PARSE_STACK_BYTES` (32 MiB, a constant of the crate). I measured the need in a debug build: 4 MiB overflows, 8 MiB passes for the worst text at the bounds (8192 bytes, 32 levels), so 32 MiB is four times the need. The memory is reserved, not used. A thread that cannot start is a syntax error of the contract (`the thread that parses the expression could not be started: ...`), and a parser that panics is another, never a panic of ours.
  - `bounded` counts each prefix `!` or `-` as one level, and each ternary open in a bracket as one (`a ? b : c ? d : e` nests the rest of the text in the first `?`); `,` ends the ternaries of its bracket. A right-nested ternary over 32 levels now gets the bound's message, not the parser's.
  - A newline, a carriage return and a tab of the engine's message in a `when` error are printed `\n`, `\r`, `\t` (`as_written` in `crates/codebase-plan/src/types.rs`, used for the CBK-0362 text), not `\u{a}`. The other control characters stay `\u{..}`, and the existing test that pins that for names is unchanged.
  - `an_undeclared_process_variable_never_reaches_when` pins `declared_values` as asked. It passes on the old code too (a pin, not a fix).
- **K2, words of the plan and the report.**
  - `codebase_report::steps::Resolver` finds, for a step skipped because a step blocked it, the step or task at the start of the chain. The phrase is `skipped: blocked by lint (fmt failure)`; the step right behind the failure keeps `blocked by fmt`, so every existing golden is unchanged. A chain that starts at a task names the task (`blocked by lint (p#build failure)`). The same text is in the final block, the transition line, the Markdown detail, the title of a check run, and the `title` of the run JSON (a text field, no schema change).
  - The run JSON schema is not changed. Its `skipped.by` already carries the step that blocked the step directly (not the root); I left it as it is and said so in `docs/run.md`.
  - `escape_md` escapes `&`, `~`, `@`, a `#` that starts a word, the `:` of `://`, the `.` of a word-initial `www.`, and the characters of tables as before. Same function for the Markdown rows and headings, the check run titles and the summaries (not the check run names, which are identifiers).
  - The Markdown and the check runs follow the order of `plan.targets`: `in_the_order_of_the_targets` in `crates/codebase/src/run/mod.rs` sorts the graph and string instances (stable) and maps the `posted` flags of the run JSON back to the plan's step order.
- **K3, the live block and the tracker.**
  - `crates/codebase-report/src/width.rs`: a documented table of widths (0, 1, 2). No dependency was added: `unicode-width` is not in `Cargo.lock`, and a pinned one would have had to pass `cargo deny`, which I could not run offline.
  - `frame_rows(instances, now_ms, width, rows, colour)` cuts by columns and gives at most `rows` lines: the not-done instances first, then the last done ones, in the plan's order, and a last line `... n more`. `frame` is `frame_rows` with no limit. The writer passes `rows - 1`, with `rows` from `LINES` (24 when unknown).
  - The tracker keeps the owners of each task, the final `Done` of each instance and a `Resolver`; an event touches one instance, not all. A plan of more than 100 instances is handed to the live writer at most once every 25 ms (`wait` and `finish` draw what is left), a small plan every change as before.
  - `crates/codebase/src/main.rs` was not touched.
- **K4.** `report_md_to_a_write_only_file_gets_the_table` makes the repository and the file owned by `nobody` (65534) and runs the binary as that uid, with `CommandExt::uid`, when the tests run as root (found by the owner of a file the test creates). Otherwise it runs as before.

## Milestone to check

| Id | Check | Tests |
| --- | --- | --- |
| K1 | text at both bounds parses on a 2 MiB test thread, 40 prefix operators and a 33-level ternary get the bound's message, no `\u{a}` in a `matches` error, undeclared variables never reach `env` | `crates/codebase-rules/tests/bounds.rs` (5 new), `crates/codebase/tests/step_rules.rs::a_matches_error_prints_no_unicode_escape_for_the_characters_the_author_wrote`, `::an_undeclared_process_variable_never_reaches_when` |
| K2 | chain `fmt` -> `lint` -> `test` names `fmt` in the final block, the Markdown, the title; each of `&`, `#`, `~`, `@`, `https://x` escaped; mixed run in the plan's order | `crates/codebase-report/tests/steps.rs` (5 new), `crates/codebase/tests/run_checks.rs::a_step_behind_skipped_steps_names_the_failed_step`, `crates/codebase/tests/run_string_checks.rs::a_mixed_run_lists_its_workflows_in_the_order_of_the_targets` |
| K3 | CJK, emoji, combining and full-width ids cut by columns; at most `rows` lines; 4000 chained steps | `crates/codebase-report/tests/steps.rs` (6 new), `crates/codebase/tests/run_checks.rs::a_live_block_never_has_more_lines_than_the_rows_minus_one`, `crates/codebase/src/run/steps.rs::the_tracker_takes_4000_chained_steps_in_under_two_seconds` |
| K4 | the write-only test runs as an unprivileged uid when root | `crates/codebase/tests/run_checks.rs::report_md_to_a_write_only_file_gets_the_table` |

`cargo test -p codebase-rules -p codebase-plan -p codebase-report` and `cargo test -p codebase --bin codebase --test run_checks --test run_string_checks --test run_steps --test run_steps_modes --test run_checks_github --test run_json --test run_output --test cel_bounds --test step_rules --test plan_steps --test plan_cli` pass here. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. The workspace tests are the gate's (DEC-0065); `cargo deny` was not run.

## Measurements asked in K1

- NB-0101 N7, 4 axes x 64 values, release: 1.0 ms at the plan (`a_product_over_256_is_refused_before_anything_is_expanded` of `codebase-plan`, timed in a scratch edit, not committed). The `codebase` binary itself was not built in release; the existing binary test asserts under 1 s in release and 10 s in debug.
- NB-0114 N2, the largest value the bounded `map` chain makes: by a search over bodies of k terms (`s + s + ...`) and chain lengths allowed by `bounded`, the best is 3 terms and 7 calls, 3^7 = 2187 times its input, evaluated in 1.2 ms in release (`size(...)` returned 2187). NB-0114 N2 says about 7000 for another shape; I did not find it again.

## Replay on the old code

One scratch worktree (`/tmp/mis62-old`, its own target directory), only the named tests.
- K1: on 7738e43, the 40 prefix operators test and the ternary test fail (the old text is accepted or gets the parser's message). The text-at-both-bounds test first aborted with a stack overflow (the old tests used a wrong text, below); with the fixed text it fails on the depth count of `!`.
- K3: the tracker test fails on 7738e43 after 7.0 s in debug (it also fails on the phrase, which the old code does not make).
- K4: on e7fcf23 (the code before MIS-0060's fix, J3), `report_md_to_a_write_only_file_gets_the_table` as root fails with `warning[CBK-0552] ... Permission denied (os error 13)`. The old test passed there as root. The write-only fix of MIS-0060 (separate read-only open) is the one this test now proves.

## Where the contract left room

- The stack is 32 MiB; the tracker's throttle (100 instances, 25 ms) is mine. Without a threshold, the live tests that look for a green `✓` in a quick run failed (`colour_follows_no_color_and_clicolor_force`): below 100 instances every change is a frame, as before.
- `frame_rows` is a new function and `frame` stays: the signature of `frame` did not change, so `main.rs` and the old calls did not move.
- The check run names are not escaped (they are identifiers the check list shows); titles and summaries are.
- The failure word of a task at the start of a chain is `failure`, as for a step.

## Tests fixed after their commit

- `crates/codebase-rules/tests/bounds.rs`: `at_both_bounds` first built its brackets text by hand and it was over the bound; it now takes the deepest text that `bounded` accepts for each construct (`deepest`), and checks that one more is refused (commit 8061ece).
- `crates/codebase-report/tests/steps.rs`: the test helper `columns` did not know hiragana and katakana (U+3040-30FF), so the CJK id was counted short; fixed in the K3 code commit.
- The K2, K3 and K4 tests are in one commit (a0d35b4), with a stub `frame_rows` that ignores `rows`, so that it compiles; the code is one commit per milestone (K1 8061ece, K2 87e85ea, K3 801561d).

## What I could not do

- Run `cargo deny check` (offline); no dependency was added.
- A release build of the `codebase` binary for the 4 axes timing.
- Check the Windows build (no Windows here): the parse thread and the `LINES` read are portable; the K4 test is `cfg(unix)` as before.
- The summary line of a task blocked through a skipped step still says `needs step lint, which was skipped` (`crates/codebase-run/src/text.rs`, outside `touches`): NB-0119 N1.

## Decisions and notes

NB-0101, NB-0102, NB-0114: the points fixed are marked `fixed (MIS-0065)` with their test. NB-0119 holds my leftovers.
