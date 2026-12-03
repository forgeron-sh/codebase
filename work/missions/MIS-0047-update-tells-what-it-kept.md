+++
id = "MIS-0047"
title = "`codebase update` says what it kept and remembers it, a fresh Rust repository says what to do first, and the package name is read the way cargo reads it"
initiative = "INI-0011"
status = "done"
depends_on = ["MIS-0046"]
decided = ["DEC-0030"]
touches = ["crates/codebase-template/", "crates/codebase-update/", "crates/codebase/src/update.rs", "crates/codebase/src/pending.rs", "schema/codebase-update-status-1.json", "crates/codebase/src/scaffold.rs", "crates/codebase/tests/", "layers/rust/", "docs/update.md", "docs/cli.md", "design/04-scaffold-and-update.md", "examples/", "xtask/", "tests/", "codebase.lock", "Cargo.lock", "work/notebook/"]
risk = "T2"
needs_owner = []
+++

## Objective

From the owner points of the MIS-0043 review (O2, O3, O4):

1. **Say what was kept (O3).** When `codebase update` keeps a table the owner wrote under a newly patched key, it prints one line per kept key (`kept tasks.fmt: your table, the layer's was not applied`), in the text and in the JSON status. Today `kept_keys` is computed and never printed, and the update says "no conflict".
2. **Remember it (O4).** A table kept as the owner's is recorded as owner's in `.codebase/answers.toml` (or the lock), so that a later release that changes that task does not turn it into a conflict (`tasks.fmt.script changed on both sides`): it stays kept, and is reported again in one line. `docs/update.md` says exactly when a kept table stops being kept (the owner deletes it).
3. **A fresh Rust repository says what to do first (O2).** `codebase new --shape rust-workspace` ends with a `Next:` line that names `codebase add crate <name>` before `codebase run check`, and the README of `rust-workspace` says so. The engine is not changed for this.
4. **Read the package name like cargo.** The tasks of `layers/rust` get the name through `cargo metadata --no-deps --format-version 1` (or `cargo pkgid`) instead of `sed`, so a single-quoted `name` or a `[lib] name` before `[package]` works.

## Why

The MIS-0043 review (valid) found that an owner's `[tasks.fmt]` silently replaces the layer's, and that the same table becomes a conflict at the next release. An owner cannot trust `update` if it says "no conflict" and then conflicts on a file it did not seem to touch.

## Constraints

- Tests first, the checks that guard each point run on the old code (say which fail). The reviewer replays the v1.1.0 to v1.2.0 scenario of the MIS-0043 review (a v1.2.0 that changes the `fmt` script).
- `codebase update` stays a transaction; this mission does not fix the interrupted-write ordering (NB-0084) but must not make it worse.
- Recorded as owner-kept state only in files Codebase already writes; no new file at the root.
- Never edit a decision.

## Acceptance checks

1. Update that keeps an owner's `[tasks.fmt]` prints the kept line, exit 0, and `update --status --json` lists it.
2. A later release changing the layer's `fmt` does not conflict and prints the line again; deleting the owner's table makes the layer's task come back at the next update.
3. `codebase new --shape rust-workspace --defaults` prints a `Next:` line with `add crate`.
4. A crate with `name = 'x'` and one with a `[lib] name` before `[package]` pass `run check`.

## Out of scope

Per-rule severity of built-ins (O1: the owner accepted error), Windows tasks, the remote cache.

## Log

- 2026-12-03 created from the MIS-0043 review. O1 is settled: `exact_versions` stays at error, which is the honest state of the policy of Codebase and Ward.
- 2026-12-03 coder: blocked on one part of acceptance check 1. Points 1 (the `kept` line of `update`), 2 (`[kept]` in `.codebase/answers.toml`, kept at the next release, given back once deleted), 3 (`Next:` line, `AGENTS.md` of rust) and 4 (`cargo metadata`, rust 1.2.0) are built and tested (`work/runs/MIS-0047/report.md`). `update --status --json` listing the kept tables needs `schema/codebase-update-status-1.json` (the committed schema of `Status`, which denies unknown fields) and `crates/codebase/src/pending.rs` (which prints `--status`); neither is in `touches`. The owner can add both to `touches`, and the rest is a small change (NB-0095). The README of `rust-workspace` is seeded from `layers/base`, also outside `touches`: not changed, said in the report.
- 2026-12-03 orchestrator, under the owner's delegation, after the coder's block on `update --status --json`: `crates/codebase/src/pending.rs` and `schema/codebase-update-status-1.json` are added to `touches` (the `kept` list in `Status`, its committed schema, one more assertion). The README of `rust-workspace` is NOT part of this mission any more: it is seeded from `layers/base`, finished by MIS-0044; the `Next:` line and the rust layer's `AGENTS.md` carry the message (objective 3 reads so). One more requirement from the owner's machine: the owner works on macOS, whose `awk` is BSD awk, and the tasks run under `sh`. The package-name lookup of objective 4 must use POSIX awk only (no gawk extension: no `match` with an array, no `gensub`, no `\s`, no `strftime`), be tested with `mawk`, `busybox awk` and `gawk --posix` where they can be installed here (say which), and must not depend on GNU `sed` or `grep` options either.
- 2026-12-03 coder: `update --status [--json]` lists the kept tables (`kept`, schema regenerated). The lookup was already POSIX (no change to the template); it is now tested under original-awk (BWK, the awk of macOS), mawk, busybox awk and `gawk --posix`, all four installed and run here. A mutation that uses `match` with an array fails the test under original-awk. The scripts use no `sed` or `grep`. README dropped as decided above. Status `review`.
- 2026-12-03 coder, fix round 1 (`work/runs/MIS-0047/fix-round-1.md`): F1, F2, F5 and F12 of the review fixed, tests first; rust stays 1.2.0 (not released), lock re-pinned, examples regenerated. D1 to D4 left to the owner in NB-0095. Status stays `review`.
- 2026-12-03 review: valid, no blocking finding (`work/runs/MIS-0047/review.md`, CI run 47218547075 green on 39e915c). Fix round 1 (F1 the `Next:` line, F2, F5, F12; `work/runs/MIS-0047/fix-round-1.md`) verified by the orchestrator, no second review (no blocking finding). Done. Owner decisions D1 to D4 are in NB-0095.
