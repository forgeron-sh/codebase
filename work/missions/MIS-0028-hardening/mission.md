+++
id = "MIS-0028"
title = "Hardening: the defects the reviews of INI-0003 left in the notebook that can crash or lose data"
initiative = "INI-0003"
status = "done"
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
- 2026-11-29, coder (Opus), `claude/mis-0028-hardening`: three items, tests first then code (9f7e54b and e69adfc J1, 5b6dd1c and 19d4d31 J2, e7c15d5 and b6dfea9 J3). H1: the selector parser counts open levels of `!` and `(` together against a private `MAX_DEPTH = 64` and gives a `SelectorError` naming the limit and the 1-based character position; the grammar is unchanged. H2: `codebase lock` reads the `[files.*]` entries from the existing lock and writes them back, as it does the tools. H3: after opening a slot or holder file the broker checks it is the file it looked at (`dev` and `ino` on Unix; off Unix the path is checked again), sweeps its own `<class>.<n>.holder.<pid>.<counter>.tmp` leftovers while holding that slot's lock, creates `locks` 0700 and files 0600 on Unix, never removes a temporary file it did not create, and refuses `com0` and `lpt0`. fmt, clippy, nextest (1090 tests, 1 failure: the `/etc/passwd` one), deny, lint-selftest and `xtask shop --check` pass on Linux; CI green on all three systems at b6dfea9 on the first pass. No file outside `touches`; no new dependency.
- Where the contract left room, the coder chose (confirmed by the orchestrator, most conservative): each caller keeps its existing exit code for a deep selector (`[[rule]] for` CBK-0300 exit 2; the plan's task `for`, layer `for` and command line CBK-0520 exit 1); the depth counts `!` and `(` together; the files table is rewritten in Codebase's layout in the order of the paths (a hand-reordered or hand-formatted table is normalised, comments dropped: documented); the sweep removes only regular files with exact names (plain digits, no leading zero) and never a name carrying its own pid; no file identity comparison on Windows (`file_index` is unstable in `std`), the path is re-checked after the open and the limit is written in `docs/resources.md`; 0600 also for the temporary holder file; CBK-0538 reused for a swapped slot file; 30 000 levels instead of 50 000 for the command-line test on Windows (command line limit).
- 2026-11-29, reviewer (fresh, Opus, light lane, `work/runs/MIS-0028/review.md`, under the sandbox rules after the incident of MIS-0027): valid, no blocking finding; eleven mutations each caught (no depth check, files write-back dropped, `dev`/`ino` comparison skipped, sweeping any `*.tmp`, other classes or slots, directories and links, names with the own pid, modes 0777/0666, removing a planted temporary file, `com0` accepted, sweeping before the lock is taken); no stack overflow in the parser, the matcher or the drop up to 1 000 000 levels or terms (a 1 000 000-term chain: parse about 160 to 210 ms, 165 MB peak in release); a lock with files is written back byte for byte and every unreadable-lock case is still refused; near-miss temporary names kept (18 cases) and exact names of another pid removed; modes 700/700/600/600 under umask 000, 022, 027 and 077; 5 and 20 competing processes never double-held, 30 `kill -9` runs never stuck.
- Not re-reviewed beyond this pass. Notebook: NB-0035 is fixed by this mission; NB-0034 (the `[files.*]` loss) and the listed items of NB-0042 are fixed; NB-0044 holds what is left.

