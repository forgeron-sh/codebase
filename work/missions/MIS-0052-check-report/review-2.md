# MIS-0052 review, round 2 (reviewer, full lane, fresh session)

Reviewed: `claude/optimistic-ptolemy-frzxhv` at f9137b5 (fix round 1: f13c8d6 and 3680feb for B1, 8210015 and f05712c for B2 and N3/N11, merged). Round 1 reviewed 073b3d6. Mission base bfd59eb.

## Verdict: valid

B1 and B2 are fixed, I re-checked both from my own code and my own runs, and found no new blocking finding. Two small behaviour changes come from the N3 fix (a spurious warning on `--report-md /dev/null`, a write-only file now refused); they are non-blocking, see N13 and N14.

## Blocking findings of round 1, re-verified

**B1 (a gate says `cancelled` while a step it needs still runs): fixed.**
Change: `crates/codebase-run/src/schedule.rs` `announce_steps` now announces a step with tasks only once the steps it needs have announced, as a gate already was (a step skipped when the plan was made still ends at once). The culprit of a gate is therefore always read from steps that have ended.
- Round 1's repro with the real debug binary (tasks `t0` `exit 3`, `t3` `sleep 1.5`, `t2`; steps `s0=[t0,t3]`, `s2=[t2] needs s0`, `s3=[] needs s2`): stderr `s3: failing: s0 failure` after the end of `s0`, final block `✗ w / s3  failing: s0 failure`, JSON `title` the same. Same result with `--continue`, `--jobs 1`, `--jobs 1 --continue`. With a `timeout = "300ms"` task: `failing: s0 timed_out` in all three places (the word is the conclusion `timed_out`, as DEC-0059 asks).
- On a real pseudo terminal (80 columns, `NO_COLOR`): the frames show `. w / s3  waiting for s2` then `✗ w / s3  failing: s0 failure`, never `cancelled` and never two different words in a row (default flags and `--continue --jobs 1`).
- With `--fail-fast` the word `cancelled` does appear (`s3: failing: s0 cancelled`), and it is true: `s0` is genuinely cancelled there (`! w / s0  cancelled after 0.0s`), and stderr, live frame, final block and JSON all agree.
- Other plan shapes, all with stderr end lines, final block and JSON `steps` (`state`, `title`) compared, each under none, `--continue`, `--fail-fast`, `--jobs 1`, `--jobs 1 --continue`: gate behind a gate behind a failing step (`g1: failing: s0 failure`, `g2: failing: g1 failure`, then the step behind `g2` `skipped: blocked by g2`); a diamond (`a` fails, `b` slow, `c needs a,b`, gate `g needs a,c`: `g: failing: a failure` only after `a`, `b` and `c` ended); steps declared in reverse order of their needs (the plan sorts them, same lines as the straight order); `when = "false"` root with a dependant and a gate (`skipped: when is false`, then success); a `platform` matrix with another platform's instance (`skipped: platform darwin-arm64`, gate successful); a `project` matrix over three projects with one failing and one slow (`pub: skipped: blocked by unit (packages/b)` is announced only after the slow `unit (packages/c)` ended, `done: failing: unit (packages/b) failure`); a flaky task with `retries = 1` (`successful in 0.0s (flaky)`, gate successful). No `cancelled` word appeared except under `--fail-fast` where a step was really cancelled. Every step has exactly one end line on stderr, in all runs: no lost transition line.
- No deadlock: every run finished at its natural time (e.g. 1.5 s for a 1.5 s task), and independent steps still run in parallel (`diamond`: `b` ran 1.5 s beside `a`; total 1.5 s). A step with tasks is held back only for its announcement, never for its start: `git diff` of the fix shows `announce_steps` is the only scheduler function touched, and it only emits `Event::StepFinished`. SIGINT to the group and SIGTERM to the process during a chain `s0 -> s2 -> s3` plus an independent `s4`: exit 130, one `cancelled` line for each of the four steps, final block with four `!` lines, JSON agrees.
- The new checks fail on the old code (replay: a copy of the head with `schedule.rs` and `run/mod.rs` of 073b3d6, its own `CARGO_TARGET_DIR`; `cargo nextest run -p codebase-run --test steps -p codebase --test run_checks`, 28 tests): 3 fail, 25 pass. Failed: `a_thousand_random_plans_obey_the_oracle_and_are_deterministic` (a step ended before a step it needs, 1000 seeds), `a_step_is_said_to_end_after_the_steps_it_needs_and_a_gate_names_their_real_word` (the repro), `a_file_without_a_final_newline_does_not_get_the_heading_glued_to_its_last_line`. The one changed existing assertion, `check_events` in `crates/codebase-run/tests/steps.rs` (`step.tasks.is_empty()` became `step.skip.is_none()`), strengthens the check: it now asks of every step that was not skipped at plan time what it asked of gates only. Nothing weakened.

**B2 (`docs/run.md` sentence on fields that change, synopsis): fixed.** Line 163 now reads "`duration_ms`, `waited_ms` and the `title` of a step (its phrase holds a duration, rounded to 100 ms) are the only fields that change between two runs of the same plan". True: my two runs of one plan differ in `title` only when the rounded duration crosses a boundary, and in the three fields otherwise. Line 3 lists `--plain`, `--report-md <file>` and `--checks github` in the synopsis, and the options table already listed them.

## Byte identity and scheduling (against bfd59eb, own build, own target dir)

Scratch repository, real `sh` tasks, pipes, durations masked, lines sorted (tasks run in parallel), stdout, stderr, exit code and the run JSON with `duration_ms` and `waited_ms` masked: `run t2`, `run t2 t3 --jobs 1`, `run t0 t3 --continue`, `run tt t2` (a timeout), `run plain` (a workflow of strings), `run bad` and `run bad --continue` (a failing string workflow), `plan plain`, `plan bad --json`: identical. `run t0 t3 --fail-fast` differed in one run, then I ran it 25 times on each binary: both give both outcomes (`2 failed, 2 interrupted` and `1 failed, 3 interrupted`, old 16 and 9, new 12 and 13), a race between two simultaneously failing tasks that exists on the old code: not a regression. The scheduling order of tasks was not touched by the fix (only the announcing of steps), and the tests of the scheduler (`schedule`, `waiting`, `document`, `steps`) pass.

## `--report-md` newline behaviour

`append_markdown` (`crates/codebase/src/run/mod.rs`) now opens the file with `read(true)` and `append(true)`, reads its last byte, writes a newline first when it is not one.
- Empty file: heading at byte 0, no blank line added. Missing file: created. File `x\n`: `x\n### w`. File `x` (no newline): `x\n### w`. File `x\r\n`: `x\r\n### w` (no extra newline). File `\n`: unchanged, heading after it. A fifo with a reader: receives the Markdown. `--report-md /dev/stdout` on a pipe: the Markdown is written (before the summary, as before).
- A file that does not end with a newline is documented in `docs/run.md` (line 145).
- Two surprises, both non-blocking: N13 and N14 below.

## Commands (my own run, own `CARGO_TARGET_DIR`s outside the repository, removed at the end)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run --workspace --locked` | 1624 run, 1624 passed, 10 skipped, 188.989 s |
| `cargo xtask shop --check` | exit 0 |
| `codebase check --strict` | exit 0, `0 errors, 0 warnings, 1 info, 16 rules` (the info is `no-secrets` not run at level 1) |
| `codebase check --strict --delegates` | exit 4: `rule no-secrets needs gitleaks, which is not on the PATH`. `gitleaks` is not installed in this session, so this one command could not be run here. I grepped the added lines of `bfd59eb..HEAD` for token, key and password patterns: nothing but the canary `codebase-canary-token-not-a-secret-7f3a`. The orchestrator must run it on a machine that has `gitleaks` (the CI `check` job does) |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `cargo xtask lint-selftest` | `lint-selftest passed` |

Mission tests by name, 5 runs in a row (`codebase-report --test steps`, `codebase-github --test completed`, `codebase-run --test steps --test document --test schedule --test waiting`, `codebase --test run_checks --test run_checks_github --test steps_durations --test repository_check_task`): 96 tests, 96 passed in each run; nextest times 2.396 s, 2.318 s, 2.359 s, 2.361 s, 2.369 s. (Round 1 counted 94: the fix round added two CLI tests.)

## Scope of the fix round

Files changed by the fix round: `crates/codebase-run/src/schedule.rs`, `crates/codebase-run/tests/steps.rs`, `crates/codebase/src/run/mod.rs`, `crates/codebase/tests/run_checks.rs`, `docs/run.md`, `work/runs/MIS-0052/fix-round-1.md`: all inside `touches`. No decision or mission contract was edited. No `Cargo.toml`, `Cargo.lock` or `deny.toml` change. No `unwrap`, `expect`, `panic` or indexing added (the new code uses `?`, `is_ok`, `read_exact` and slices by pattern). Tests were committed before the fix each time (f13c8d6 before 3680feb, 8210015 before f05712c), and each failed before it (replay above).
The merge also brought `work/FLOW.md` (fdd49c7, "FLOW describes the CI without gate and observe": this answers F1 of round 1 about the removed `gate` job and `observe` workflow) and `.github/workflows/nightly.yml` (855dfe0, "the CEL timings get two more tries on a shared runner"). Neither belongs to the mission's `touches`, neither is a coder change of this fix round, and neither affects the code under review. `work/FLOW.md` is outside `touches` too; I take it as the orchestrator's bookkeeping and do not judge it.

## Round 1 findings that remain open (all non-blocking, unchanged)

F2 (a workflow of strings is not reported as checks: disclosed, `codebase-plan` is outside `touches`; MIS-0053 must decide), N1 (frame lines cut by characters, not columns), N2 (`--checks github` not interruptible, no total deadline; the fix note says it was left for the notebook), N4, N5 (a block taller than the terminal), N6, N7, N8, N9 (the scheduler's events are now fuzzed with the order property; the binary's tracker is still not), N10, N12.

## Notebook candidates (non-blocking)

N13. `--report-md /dev/null` now prints `warning[CBK-0552]: the report cannot be appended to /dev/null: failed to fill whole buffer`, with exit code unchanged. Cause: the new code seeks to the end minus one byte and calls `read_exact`; on `/dev/null` the seek succeeds, the read returns end of file, and the `?` turns that into the warning. A writable file is reported as unwritable, and the message is misleading. Treat an end of file on that read as "no last byte" (last stays `\n`), and add a test with `/dev/null`. This worked silently in round 1.
N14. The same change opens the file for reading too: a write-only file (mode `0200`, owner `nobody`, run as `nobody`) now gives `CBK-0552: Permission denied` and the file is left untouched; in round 1 the append-only open wrote it. `$GITHUB_STEP_SUMMARY` is readable by the runner, so GitHub is not affected, but "nothing else of the file is read" (R3 and `docs/run.md`) is no longer literally true: the last byte is read. Either read it through a second read-only open and ignore its failure, or say so in `docs/run.md`.
N15. A gate behind a skipped step names the real conclusion of the step that caused the skip, which under `--fail-fast` reads `failing: s0 cancelled` (`s3 needs s2`, `s2` blocked by the cancelled `s0`), while a gate that needs the cancelled step directly is `cancelled` (`g1: cancelled`). Both are consistent in every output, but the two gates of one run get different words for the same cause. DEC-0059's wording for a gate behind a cancellation is worth settling.
N16. `codebase check --strict --delegates` needs `gitleaks` on the PATH; a reviewer session without it cannot run the command `AGENTS.md` and `work/FLOW.md` ask for. Say in `work/prompts/reviewer-full.md` what to do then (run it on the orchestrator's machine, or grep).
