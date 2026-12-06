# MIS-0041: report of the coder (condensed by the orchestrator)

Built: `codebase run --json <file>` (`codebase-run/1`, schema `schema/codebase-run-1.json`), `--annotate github` (flaky tasks and tests as workflow commands, notice after 10), the task key `reports = ["junit:<glob>"]` (CBK-0560), the crate `codebase-junit` (roxmltree 0.21.2, no DTD, 1,000,000-node limit), read-after-attempt with stale detection and limits (16 MiB per file, 64 MiB and 100 files per attempt, CBK-0561..0565), `research/junit-xml.md` and six real samples (vitest, nextest, bun; spike S6). 12 commits on b3742fc, Linux only.

Results (Linux): 1289 passed, 9 skipped; clippy, fmt, cargo deny, lint-selftest, shop --check clean. `codebase-broker` slot test failed once under load, passed on rerun (notebook candidate).

Deviations: commit 71402ca (J4 tests) does not compile on its own (no stub for `Flaky`); history not rewritten. One test fixed after its commit (run_junit.rs helpers used JSON indexing, clippy). The 64 MiB limit is not tested end to end. `docs/cli.md` not updated (outside touches, MIS-0040). Not verified: CI, macOS, Windows.

Decisions: test identity uses all enclosing suite names (bun nests per describe); `codebase-run` does not depend on `codebase-junit` (binary converts); matched symlinks and a link on the glob prefix are CBK-0562; a change of `reports` makes the task affected (over-selects only).

Merge note: merged with MIS-0042 by the orchestrator; conflicts in Cargo.toml, deny.toml, design/11, docs/run.md, main.rs, run/mod.rs, run/process.rs resolved by keeping both sides.
