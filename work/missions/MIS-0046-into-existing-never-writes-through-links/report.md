# MIS-0046 report (coder, condensed by the orchestrator)

Full lane (T2), base eec9341. Commits: 2dc9510 (tests), dabd3de (fix, docs), 2458e3d (status, NB-0090). Workspace on the coder's branch: 1,408 passed, 10 skipped; merged with MIS-0043 here: `-p codebase` 525 passed, `-p xtask` green, clippy clean.

## Built
A new module `crates/codebase/src/scaffold/confined.rs` decides and makes every write of `new`, `add` and the `update` transaction. `inspect(root, path)` walks a `/` path with `symlink_metadata` only: a path is never written if a parent is a link (a Windows junction counts) or not a directory, or if it holds `..`, `.`, an empty segment, or is absolute; the last component is `Absent`, `File`, `Link { dangling }`, `Directory` or `Special`. `write` creates missing parents one `create_dir` at a time, re-checks each, creates a new file with `create_new` (refuses a link that appeared after the check), overwrites an existing regular file in place, and keeps `write_atomic` (a rename) for `codebase.toml` and `codebase.lock`. `exists`, `metadata` and `canonicalize` decide nothing.

Behaviour: `new` skips a blocked path with one line `skipped <path> (<reason>)`, writes the rest, exit 0; a link to an existing file stays `kept`; a FIFO is skipped and never opened (the old code hung on it). The lock and the answers file are required: when they cannot be written `new`, `add` and `update` refuse before writing anything. `add` refuses the whole project when one file is blocked (exit 1, names the link, nothing written). `update` computes blocked paths after the `after` migrations and adds a `skipped` line after the outcome line (also in `--dry-run`); `.rej` and `.upstream` files go through the confined write. `docs/cli.md` has a new section.

Functions touched, for the merge: `scaffold.rs` `into_existing_write` (rewritten), `run_new`, `run_add`, `write_repository_file` removed; `update.rs` `apply` (new parameter) and four places in `update`.

## Checks
All in `crates/codebase/tests/write_through_links.rs` (14 tests, 14 of 14 five times in a row, all fail on the old code, the FIFO case by hanging to its 60 s deadline): the four reviewer cases (dangling `README.md`, `docs/assets` link, `docs` link, dangling `docs/assets/logo.svg`), a link two levels up, a linked merged file, a FIFO in the way and as a parent, a Windows junction (not run on Linux), a linked answers directory, a dangling lock link, `add` into a linked `crates` (exit 1, nothing outside), `add` inserting through a link, `update` keeping a managed file that became a link, `update` not creating through a dangling link. Unit tests in `confined::tests` (2). `xtask --test socle` 8 of 8 including AC2. No test changed after its commit.

## Not done (NB-0090)
`pending.rs` (`update --abort`, `write_state`) still writes through links. A file that exists can still be written through a link swapped in between the check and the write; closing it needs `O_NOFOLLOW`, so `libc` or `rustix`. An update conflict on a skipped link path still counts as open and `--continue` reads through the link.
