+++
id = "NB-0090"
title = "MIS-0046 coder leftovers: writes through links outside new, add and update"
status = "open"
+++

From the coder of MIS-0046 (`work/runs/MIS-0046/report.md`). The writes of `new`, `add` and the transaction of `update` go through `crates/codebase/src/scaffold/confined.rs`; these places do not yet.

- `crates/codebase/src/pending.rs` (not in MIS-0046's `touches`): `update --abort` restores files with `write_file` and `remove_file`, and `write_state` writes `.codebase/update/` with `write_file`. Both follow links, so `--abort` after an owner replaced a file by a link writes through it. `update` itself stops before writing when `.codebase` is a link (it requires `.codebase/answers.toml`), so the state directory is reached through a link only if `.codebase/update` itself is one. Route these writes through `confined::write`.
- An update whose open conflict is on a skipped path (a link) still counts the conflict and records it in the pending state; `--continue` then reads the file through the link to look for markers. Decide whether a skipped path should leave the conflict list.
- The race that is left: a component swapped for a link between the check and the write of a file that already exists is followed (`OpenOptions::truncate` follows links). Closing it needs `O_NOFOLLOW` and `openat`, that is `libc` or `rustix`, a new dependency. New files are safe (`create_new`).
- Reading through links is unchanged: `update` merges with what a managed link points to (the merge may then say `updated` before the `skipped` line), and `check` reads through links (out of scope by the mission).
- `codebase add` refuses the whole project when one file is blocked, while `new` skips per file; the mission wanted exit 1 for `add`, so the two differ on purpose.

From the MIS-0046 review (round 1), left open on purpose: hard links (an in-place write changes a file outside that shares the inode; write through a temporary file and a rename, or refuse `nlink > 1`); the race between the check and the open needs `openat` with `O_NOFOLLOW` (`rustix` or `libc`), a decision for the owner; the junction test never runs (no Windows runner) and passes silently when `mklink /J` fails; a layer path that leaves the repository is a skip with exit 0, it could be an error naming the layer; NFC and NFD names collide on normalising file systems.
