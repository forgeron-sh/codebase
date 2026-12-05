# MIS-0052 report (coder, condensed by the orchestrator)

Full lane, T2. Base bfd59eb, head a473f44 (about 25 commits, tests first).

- `codebase-report::steps`: the model of a check line per step instance; `Event::StepFinished` in the scheduler carries a step's final report, so the live lines, the final block, Markdown, check runs and the run JSON agree (1000 seeds).
- CLI: a live block on a Unix terminal with transition lines, `--plain`, `--report-md` (GitHub step summary, cut at 1,000,000 bytes with a "more checks not shown" row, CBK-0552), `--checks github` (one check run per step, never with task output, at most 50; past 50 one run with the table; CBK-0548 to CBK-0551).
- Run JSON: per step `conclusion`, `title`, `posted`; `StepResult` is closed so a consumer built on the old schema rejects these new fields (optional, skipped when none); a run with no workflow steps is unchanged.
- String-only workflows are not reported as checks (no `plan.steps`); `--checks` says so on stderr.
- Guard: 22 of 24 CLI tests fail on bfd59eb.
- Gate (coder): fmt, clippy workspace, nextest 1626 passed 10 skipped, deny, lint-selftest, shop --check, codebase check. Mission tests 5 runs in a row, debug builds, no timing measurement.
- Tests corrected after their commit: run_checks.rs (paired comparisons with `--jobs 1`, separator count, cut-limit value, summary regex); run_checks_github.rs (`--jobs 1`); schedule.rs and waiting.rs got the new `Event` arm with the code.
- Not exercised: Windows and macOS live mode, a real terminal, the real GitHub API (loopback server only).
