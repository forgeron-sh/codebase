+++
id = "TSK-0090"
title = "MIS-0046 coder leftovers: writes through links outside new, add and update"
status = "triage"
priority = ""
source = "NB-0090 (archive/notebook/NB-0090-mis-0046-coder-leftovers.md)"
closed_by = ""
+++

From the coder of MIS-0046 (`work/runs/MIS-0046/report.md`, `fix-round-1.md`). The writes of `new`, `add`, `update` and its `--continue`, `--abort` and `--handoff` go through `crates/codebase/src/scaffold/confined.rs`.

Closed by the fix round 1 (kept here for the record): `pending.rs` wrote through links in `--abort` (`restore`), `--continue` (lock, answers, contract), `--handoff` and the state; a conflict on a skipped path was counted and recorded in the pending state.

Still open:

- The race between the check and the open: a component swapped for a link is followed, for new files as well as existing ones (`create_new` checks only the last component). The MIS-0046 review measured 15 / 200 for `new`, 24 / 300 for `update`. Closing it needs `openat` with `O_NOFOLLOW` (`rustix` or `libc`), a new dependency: a decision for the owner.
- Reading through links is unchanged: `update` merges with what a managed link points to (it then prints the outcome line, `updated` or `conflict`, before the `skipped` line), and `check` reads through links (out of scope by the mission).
- A conflict on a skipped path is dropped from the update: the `skipped` line is the only trace of the upstream change of that path.
- `--abort` puts back a committed symbolic link (mode 120000) that the owner removed as a regular file holding the link's target: `file_at` gives the blob and an `executable` flag, not the link mode (found by reading, not tested). Older than MIS-0046.
- `codebase add` refuses the whole project when one file is blocked, while `new` skips per file; the mission wanted exit 1 for `add`, so the two differ on purpose.

From the MIS-0046 review (round 1), left open on purpose: hard links (an in-place write changes a file outside that shares the inode; write through a temporary file and a rename, or refuse `nlink > 1`); the junction test never runs (no Windows runner) and passes silently when `mklink /J` fails; a layer path that leaves the repository is a skip with exit 0, it could be an error naming the layer; NFC and NFD names collide on normalising file systems.

From the round 2 review, all older than MIS-0046 and non-blocking: (N1) a link to a directory in place of a managed file makes `update` write some files, then fail on `Is a directory` with no pending state, so `--abort` cannot undo it: classify the path as skipped before reading it; (N2) the race paragraph of `docs/cli.md` should say that `create_dir` of a missing parent follows a swapped component too, so an empty directory can be created outside; (N3) after `--continue`, `.codebase/answers.toml` records the new hash of a skipped path that was never written, so the next update loses that upstream change without a trace; (N4) `--abort` restores a committed link as a regular file holding the link target, and its last line says the path was not part of the update.
