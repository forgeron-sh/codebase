+++
id = "MIS-0028"
title = "Hardening: the defects the reviews of INI-0003 left in the notebook that can crash or lose data"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0027"]
decided = ["DEC-0039"]
touches = ["crates/codebase-rules/", "crates/codebase-broker/", "crates/codebase/", "crates/codebase-template/", "tests/fixtures/", "tests/expect/", "docs/resources.md", "docs/cli.md", "docs/store.md"]
risk = "T1"
needs_owner = []
+++

## Objective

Three defects, each reproduced by a review, each a crash or a loss of data or a way to get a wrong result silently, are closed with a test that fails before. No new feature, no format change.

## Why

They were left open on purpose while the missions that found them stayed in scope (NB-0035, NB-0034, NB-0042, NB-0036). INI-0003 is now built end to end; leaving them is how a first release gets its first bug report.

## Constraints

- **H1, the selector parser overflows the stack** (NB-0035). `Parser::not` in `crates/codebase-rules/src/selector.rs` is recursive: 50 000 `!` abort the process (exit 134), from `[[rule]] for`, `[tasks.t] for`, a layer, or the command line of `codebase plan`. Parenthesised nesting recurses in the same way. A selector deeper than a fixed limit (64 levels, a constant in one place) is a `SelectorError` with a message that names the limit and the position, and every caller that already reports a selector error reports this one the same way (exit 2 for a contract, the existing code); no caller may abort. Test: 50 000 `!`, 50 000 `(`, and a selector at exactly the limit and one level over, through the rules, the tasks and `codebase plan`.
- **H2, `codebase lock` drops the `[files.*]` entries of an existing lock** (NB-0034, measured: 26 entries lost on a copy of `examples/shop`). It keeps them, as it keeps the `[[tool]]` entries (MIS-0024): the entries are read from the existing lock and written back unchanged, in their existing order; a lock that cannot be read is refused as MIS-0024 says. Test: a lock with layers, tools and files is written back byte for byte by `codebase lock` when nothing changed, and when a layer pin changes only the `[[layer]]` block changes; the lock of this repository and of `examples/` are unchanged by `codebase lock` followed by `cargo xtask shop --check`.
- **H3, the broker leftovers** (NB-0042): after opening a slot file or a holder file, compare `dev` and `ino` (`MetadataExt` on Unix; on Windows `symlink_metadata` is checked again after the open, and what cannot be compared is said in `docs/resources.md`) with the `symlink_metadata` taken before, and refuse a file that is not the one checked (this closes the check-then-open race the second review reproduced as 12 of 200 000 reads); `<class>.<n>.holder.*.tmp` files are swept while holding that slot's lock, only names that match the exact pattern of the broker's own temporary files, never anything else; on Unix the `locks` directories are created with mode 0700 and the slot and holder files with 0600 (`DirBuilderExt::mode`, `OpenOptionsExt::mode`; the umask can only narrow them); a temporary file the broker did not create is never removed (`write_holder` must not delete a file at a name where its own `create_new` failed); `com0` and `lpt0` are refused as class names with the other reserved names. Tests: for each, with decoys inside the test's own temporary directory only (never a real system path; assert the decoy is unchanged and nothing appears outside it).
- The mission has these three items and no more. A further crash or loss of data that the coder finds in `work/notebook/`, with a measured reproduction and inside the touches, is recorded in the final message and not fixed here.
- Rust rules of `AGENTS.md`, no new third-party dependency, no `unsafe`. Error codes, if a new one is needed (a depth error for the selector may reuse the existing selector-error code), from the first free `CBK-` number (grep the crates and `docs/*.md`; the highest so far is CBK-0538). CI portability lessons: items used only by unix or linux tests are gated or imported inside the test (check by compiling a scratch copy with `sed 's/cfg(unix)/cfg(any())/g'`), generous time bounds, no `#!/bin/sh`, decoys inside the temp dir, cleanup that makes read-only trees writable first.

## Spikes

None.

## Out of scope

Everything else in the notebook. In particular NB-0037 (the layer merge dropping `!` entries: it needs a decision on the merge rule), the scheduler's quadratic cost (NB-0039), the PDEATHSIG and job-object limits (NB-0040), the plan's cost in the contract parse and the model assembly (NB-0036), real tool manifests, workflows.

## Context

NB-0034, NB-0035, NB-0036, NB-0042, NB-0043; `crates/codebase-rules/src/selector.rs`; `crates/codebase/src/extends.rs`; `crates/codebase-broker/src/`; MIS-0024, MIS-0027 (Logs and reviews).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | no selector can overflow the stack | `cargo nextest run -p codebase-rules --test selector` and `-p codebase --test plan_cli`: 50 000 `!`, 50 000 `(`, the limit and one over give the expected result or a `SelectorError` naming the limit, from the rules, the tasks and the command line, exit codes as stated, no abort (fails before: exit 134) |
| J2 | `codebase lock` keeps the files | `cargo nextest run -p codebase --test lock_keeps_tools`: layers, tools and files written back byte for byte when nothing changed; only `[[layer]]` changes with a new pin; the repository's own lock and `examples/` unchanged (the files test fails before) |
| J3 | the broker leftovers are closed | `cargo nextest run -p codebase-broker`: a file swapped in between check and open is refused (a loop-driven test with a generous bound, Unix only, decoys in the temp dir), temporary files of the broker are swept and nothing else is, the created modes are 0700 and 0600 under umask 000 (Unix only), a planted file at a temporary name is never removed, `com0` and `lpt0` are refused; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` are clean |

## Stop when

H1 needs the selector grammar to change. H2 needs the lock format to change. H3's `dev`/`ino` comparison cannot be done with `std` alone on Unix.

## Log
