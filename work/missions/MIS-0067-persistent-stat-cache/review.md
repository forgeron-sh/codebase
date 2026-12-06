# MIS-0067 review (reviewer)

Verdict: `valid`

No blocking finding. Head reviewed: `3a398bb`.

## CI cited

`ci` run 47534573989 on `3a398bb`: `scope`, `check (ubuntu-24.04)`, `action`, `checks-report` all success. fmt, clippy and the workspace tests are cited from it, not rerun. The corpus dispatch 47534584885 (`replay`) was still running when this was written: it is the orchestrator's item (C3 last line, S4), so the `soak: week counted` line is open until it ends green.

## New tests, run by name

- `cargo test -p codebase-cache --test stat`: 11 passed.
- `cargo test -p codebase --bin codebase cache::tree`: 7 passed.
- `cargo test -p codebase --test stat_cache`: 9 passed. `--test cache_run`: 50 passed. `--test explain_hash`: 52 passed, 1 ignored (not new).

## Milestones

| Line | Covering check (read) | Holds |
| --- | --- | --- |
| S1 round trip, cut/empty/unknown version ignored | `tests/stat.rs`: round trip, every cut length and flipped byte, another version with a right checksum | yes |
| S1 size/mtime/ctime/inode not trusted, 2 s rule, future time | `a_changed_size_time_inode_or_device_is_not_trusted`, `..._under_two_seconds_...`, `a_time_in_the_future_...` | yes |
| S1 atomic replace | `a_reader_never_sees_a_torn_file_while_writers_replace_it`, save-load-replace test | yes |
| S2 second tree reads nothing hashed; changed file read | `cache::tree::tests::a_second_tree_reads_no_file_the_first_hashed`, `a_changed_file_is_read_...`, racy-window test | yes |
| S2 differential, three modes | `stat_cache.rs` (old `off,fresh`, warm, cold; same size and mtime via `set_modified`, rename-replace, chmod, delete, new file, link and back) | yes |
| S3 kept listing equals a fresh one, new/ignored/deleted outputs; a miss drops it | `an_output_restored_by_a_hit_...`, `a_hit_keeps_the_listing_and_a_miss_does_not` (the `verify` hook compares with a fresh listing after every kept hit), `a_restore_that_writes_a_gitignore_lists_again`, unit `the_listing_is_kept_only_when_...` | yes |
| S4 table in `docs/cache.md`, keys at most 15 % | table present; report: 10 % here, 3.6 % generated, method and generator given | yes (numbers are the coder's; not re-measured) |
| S4 `corpus --check-manifests` | reported passing | not re-run |
| S4 corpus dispatch, `soak: week counted` | running | open, orchestrator's |

## Attempt to break the riskiest invariant (false hit through the stat cache)

Scratch repo outside the repository, debug binary, own `CODEBASE_HOME`, task `cat` with `inputs = ["src/**"]`, files older than 2 s:
- cold run ran, second run `cached`;
- rewrite with the same size and the same mtime (`touch -d`): miss (the ctime moved);
- rename-replace with the same size and the same mtime copied from the old file: miss (inode and ctime differ);
- truncated stat file (40 bytes): ignored, run `cached`, no error;
- rewrite right after a run, then a second same-size rewrite at once: both miss; after 3 s the same content: `cached`;
- new untracked file in the inputs: miss.
No false hit. Not tried: two concurrent runs on one worktree (covered only by the unit test of the torn read), and a clock-tick double write (cannot be forced, see N1).

## Rules of AGENTS.md

No `unsafe`, no new dependency (no Cargo.toml change), no `unwrap`/`expect`/`panic`/indexing outside `#[cfg(test)]` in the new library code (`stat.rs`, `tree.rs` before line 368, `gather.rs`, `run/cache.rs`). Every touched file is inside `touches`. The mission file changed only in status and Log. Tests of S1 and of `stat_cache.rs` were committed before their code; the `cache/tree.rs` tests came with the code (the coder says so, NB-0116 N6). `examples/` untouched. No secret in the diff.

## Findings

None blocking.

## Notebook candidates

- N1. The racy rule has no end-to-end test that fails without it (the coder's NB-0116 N2); a clock hook in the run would allow one. Also the `CODEBASE_TEST_STAT` variable is debug-only, which is right, but it widens the surface of `run/cache.rs`; keep it listed.
- N2. `work/flow-log.md` is in `touches` but was not edited: the thread does that row at merge (FLOW, Bookkeeping).
- N3. The measurements (C4) were not reproduced by the reviewer; the generated-repository cold run is +3.9 % (limit 5 %), close to the bar and inside the spread of the old runs. A later measure on CI hardware would settle it.
- N4. Two concurrent runs on one worktree were not exercised end to end; the last writer wins and the file is whole (checksum plus rename), which is sound, but a test with two real processes would pin it.
