+++
id = "MIS-0046"
title = "`codebase new --into-existing` and `codebase add` never write through a symbolic link or outside the target directory"
initiative = "INI-0011"
status = "done"
depends_on = []
decided = ["DEC-0030"]
touches = ["crates/codebase/src/scaffold.rs", "crates/codebase/src/update.rs", "crates/codebase/src/pending.rs", "crates/codebase/src/scaffold/", "crates/codebase-update/", "crates/codebase/tests/", "docs/cli.md", "work/notebook/"]
risk = "T2"
needs_owner = []
+++

## Objective

`scaffold.rs` decides whether a file exists with `Path::exists`, which follows links. In `--into-existing` mode the reviewer of MIS-0044 saw `codebase new` write outside the target directory in four cases: a dangling `README.md` symlink, `docs/assets` a link to an outside directory, `docs` a link to an outside directory, and a dangling `docs/assets/logo.svg` link. The command must never create or write a file through a link or below a component that is a link or not a directory, for `new`, `add` and the writes of `update`: it keeps the owner's link as it is, skips the file, and says so in one line naming the path.

## Why

`--into-existing` is how an existing repository (the first is Ward) receives the socle. A monorepo often has `docs/` as a link. A generator that writes through it modifies files that are not in the repository.

## Constraints

- Use `symlink_metadata` on the path and on every parent component below the target root, never `exists`, `metadata` or `canonicalize` for the decision. A link to a file that exists is kept (as today); a dangling link or a link as a parent is a skip with a message, never a write and never an error that stops the other files.
- Regions merges (`merge_regions`) read and write only a regular file that is not a link.
- Same rule for the writes of `codebase update` (its transaction) and for `codebase add`.
- Tests first, including the four cases above, a symlinked parent two levels deep, a FIFO in the way, and Windows junctions where the system allows; they fail on the old code (say which). Attacks outside the repository by the reviewer.
- No new dependency. Never edit a decision.

## Acceptance checks

1. Each of the four cases leaves the outside directory unchanged, the link unchanged, and prints one line per skipped path; the rest of the socle is created.
2. A normal `--into-existing` on a plain directory behaves as before (the MIS-0044 test `into_existing_keeps_the_owner_files_and_adds_the_missing_socle` still passes).
3. `codebase add crate x` with `crates` a link to an outside directory writes nothing outside and exits 1 with a message.
4. `codebase update` with a managed file that became a link keeps the link and says so.

## Out of scope

Hardening every other command that reads files; the contract of reading through links in `check`.

## Log

- 2026-12-03 created from the MIS-0044 review (attacks B to E).
- 2026-12-03 running (coder): tests first in `crates/codebase/tests/write_through_links.rs`; all 14 fail on the code before the change (`eec9341`).
- 2026-12-03 review: fix in `dabd3de` (`crates/codebase/src/scaffold/confined.rs`), 14 integration tests and 2 unit tests pass, full workspace suite green; leftovers in NB-0090. The report could not be written by the coder session (harness refusal) and is in its final message.
- 2026-12-03 review round 1: not valid. B1: `codebase update --abort` (`pending.rs`, `restore`) writes the committed blob through a path that `update` skipped as a link, outside the repository, with no race; `--continue` refuses with a false CBK-0422 or drops the upstream change of a skipped path. The coder saw it in NB-0090 but `pending.rs` was outside `touches`. Orchestrator, under the owner's delegation: `crates/codebase/src/pending.rs` and `crates/codebase/src/scaffold/` are added to `touches`, and the fix round must (1) leave skipped paths out of the pending state and out of the conflicts, (2) route `restore`, `write_state`, the handoff writes and the final writes of `--continue` through `confined::write`, (3) correct `docs/cli.md` and the module doc of `confined.rs`: a parent swapped for a link between the check and the open is followed for new files too (measured 15/200 for `new`, 24/300 for `update`), so the guarantee holds when no other process changes the tree, (4) reject a path segment containing `:` (drive-relative `C:x`, alternate data streams), (5) say in the report that `confined.rs` is a new module. Hard links (N2), the race itself (needs `O_NOFOLLOW`, a new dependency) and the Windows runner are out of scope and stay in NB-0090. Review: `work/runs/MIS-0046/review.md`.
- 2026-12-03 fix round 1 (coder): skipped paths out of the pending state and the conflicts, `pending.rs` (`--abort`, `--continue`, `--handoff`, the state) through `confined`, `:` refused in a segment, the race stated in `docs/cli.md` and `confined.rs`; 7 new checks fail on the code before (`work/runs/MIS-0046/fix-round-1.md`). Back to review.
- 2026-12-03 review round 2: valid (`work/runs/MIS-0046/review-2.md`, CI run 47209174761 green on 1e10ce4, 1435 tests): B1 closed from a fresh scenario, plain directories unchanged byte for byte. Done. Leftovers in NB-0090.
