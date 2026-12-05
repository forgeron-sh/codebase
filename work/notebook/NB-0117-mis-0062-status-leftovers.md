+++
id = "NB-0117"
title = "MIS-0062 (status --json) leftovers: the id collision, the child process of check, GitHub Enterprise, the error report"
status = "open"
+++

# NB-0117 MIS-0062 (status --json) leftovers

Non-blocking findings of the coder of the mission `MIS-0062-status-json` (`work/runs/MIS-0062-status/report.md`). NB-0116 belongs to the other MIS-0062 (the Action).

- N1. Two missions were given the id MIS-0062 (`MIS-0062-setup-codebase-action`, merged, and `MIS-0062-status-json`). The contract of this one is to be renumbered by the thread; its run files are in `work/runs/MIS-0062-status/` meanwhile. A check that mission ids are unique (and that the next free one is taken from `origin/main`) would have caught it.
- N2. The contract's `touches` lacks `crates/codebase/src/check_update.rs`, which its own Context asks to edit (move the layer-status function so that both commands call it). The edit was made (a move, `Latest::status`), outside `touches`.
- N3. `codebase status` evaluates the conformance by running `codebase check --format json` as a child of the same binary, because `check::evaluate` prints its diagnostic and returns only an exit code (`check.rs` was outside `touches`). A function of `check.rs` that returns the diagnostics would let `status` run in process, and the reason of an `error` report would not depend on reading the first line of a standard error.
- N4. An `error` report holds no findings, waivers, toolchains or projects, even when the contract loads and only the lock is invalid. A fleet that wants the waivers of a half-broken repository would need the report to keep what it could read.
- N5. A GitHub Enterprise `origin` is `forge = "unknown"` (only `github.com` is recognised); `GITHUB_REPOSITORY` makes it `github` in CI. The forge enum is where a second forge goes (DEC-0036).
- N6. `repo.default_branch` is absent in a shallow checkout of Actions (no `refs/remotes/origin/HEAD`); `docs/status.md` says so. The default branch could also come from `GITHUB_EVENT_PATH` (`repository.default_branch`) without a network call.
- N7. A layer in a lock with no `extends` in the contract (as the fixture `tofu`) is listed and, with `--latest`, asked for: the lock is the source of the list, not the contract.
- N8. `codebase-status` has no test that the text form stays one line per field for a very long `source`; it never wraps.
