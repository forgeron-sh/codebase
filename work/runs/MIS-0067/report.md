# MIS-0067 report (coder)

Branch `claude/project-thread-owej35`. No spike. The contract was not edited (status and Log only).

## What was built

- S1, `crates/codebase-cache/src/stat.rs` (new, pure, no dependency): `StatCache`, a map `path -> (size, mtime_ns, ctime_ns, inode, device, recorded_ns, digest)`, a hand-written versioned format (magic, version, count, entries, trailing SHA-256), `decode` that gives an empty cache for anything that is not a whole file of this version, `save` under a temporary name then `rename`, `file_for(home, root)` = `meta/stat/<sha256 of the root>`. `trusted` returns a digest only when the stamp is equal on every field and `max(mtime, ctime) + 2 s <= recorded_ns`; a time in the future is therefore never trusted.
- S2, `crates/codebase/src/cache/tree.rs`: `DiskTree::open_with(root, stats)` reads a regular file's digest from the stat cache, else hashes it and records it (the clock is read before the file is looked at). `open` (used by `explain hash`, `cache verify`) is unchanged and has no memory. `crates/codebase/src/run/cache.rs`: `On` loads the file when the run starts, hands it to each tree, takes it back when the tree is let go, drops the paths no longer listed and saves when something changed, at the end; only a run with the task cache on has an `On`, so `--no-cache`, `--observe` and the switches turn it off with the rest.
- S3, the listing across hits: `restore::apply` now returns an `Effect` (files and links deleted, files and links written). `DiskTree::listed_the_same_after(effect)` is the rule of C2 (every path written is listed or existed before and was not listed; nothing listed was deleted and not written again; no `.git*` or `.ignore` path written or deleted), plus, in `On::finished`, "no other restore is under way". On a hit that passes, the listing is kept and the files already read are forgotten (`DiskTree::forget`); anything else (a miss, a built-in step, an uncached task, a failure, a hit that does not pass) drops the tree as before.
- A change the contract did not list, inside `touches` (`crates/codebase/src/cache/gather.rs`, `run/cache.rs`): with the first two in, the keys were still 37 % of a warm run here. A callgrind profile of the warm run put 65 % of the instructions in `Setup::new`, which walked every listed file (owner of each, lockfiles) for each key. `Layout` (projects, edges, owned files, lockfiles, global files) is now made once for a listing, kept with it, let go with it; `Setup::new` keeps its signature (explain.rs is outside `touches`) and builds its own layout, `Setup::with_layout` takes one.
- A debug-only variable `CODEBASE_TEST_STAT` (`off`, `fresh`, `verify`), read like `CODEBASE_TEST_CACHE_FAIL`, so that a test runs the old behaviour (no stat cache, listing after every task) beside the new one and sees whether the listing was kept and equal to a fresh one.
- Documents: `docs/cache.md` (new section "The stat cache and the listing", "The cost of hashing" with the new numbers and the old ones, the limits line), `docs/run.md`, `design/06` section 12 (built; revisit rule restated on the keys), INI-0004 (out-of-scope list and Log), NB-0116 (NB-0106 V5 and NB-0107 N6 fixed).

## Milestones to checks

| Line | Check |
| --- | --- |
| S1 round trip; truncated, empty, unknown version ignored | `crates/codebase-cache/tests/stat.rs`: `a_round_trip_keeps_every_entry`, `a_file_that_is_cut_empty_corrupt_or_of_another_version_is_ignored` (every cut length, every flipped byte), `another_version_is_ignored_even_when_its_checksum_is_right` |
| S1 changed size, mtime, ctime, inode not trusted; 2 s rule; future time | `a_changed_size_time_inode_or_device_is_not_trusted`, `a_file_stable_for_under_two_seconds_is_not_trusted`, `a_time_in_the_future_is_never_trusted` |
| S1 file replaced atomically | `the_file_is_saved_loaded_and_replaced`, `a_reader_never_sees_a_torn_file_while_writers_replace_it` (3 writers, 300 reads), `the_file_of_a_worktree_is_named_by_the_digest_of_its_root` |
| S2 a second tree reads no file the first hashed; a changed file is read | `cache::tree::tests::a_second_tree_reads_no_file_the_first_hashed`, `a_changed_file_is_read_whatever_its_size_and_time`, `a_file_hashed_within_two_seconds_of_its_last_change_is_read_every_time` (includes the forged same-stamp entry and the future time) |
| S2 differential on three modes | `crates/codebase/tests/stat_cache.rs`: old (`off,fresh`), warm, cold; unchanged tree, same size and same mtime (`File::set_modified`), rewrites in the 2 s window, replace by rename, chmod +x and back, tracked and untracked deletion, new untracked file, file to link and back |
| S3 kept listing equals a fresh one after each hit, new / ignored / deleted outputs | `stat_cache.rs`: `an_output_restored_by_a_hit_that_was_new_ignored_or_deleted_gives_the_same_keys`, `a_hit_keeps_the_listing_and_a_miss_does_not` (the `verify` hook compares the kept listing with a fresh `DiskTree::open` after every kept hit), `a_restore_that_writes_a_gitignore_lists_again`; unit: `the_listing_is_kept_only_when_a_restore_leaves_it_as_git_would_give_it`, `a_tree_forgets_what_it_read_and_keeps_its_listing` |
| S3 a miss still drops it | `a_hit_keeps_the_listing_and_a_miss_does_not` (first run: no listing kept) |
| S4 table of `docs/cache.md`, keys at most 15 % | measured below: 10 % and 3.6 % |
| S4 `cargo xtask corpus --check-manifests` | passes |
| S4 the corpus dispatch | not run by the coder (the orchestrator's, after the push) |

Run locally, targeted: `-p codebase-cache --test stat`, `-p codebase` (`--bin codebase cache`, `stat_cache`, `cache_run`, `cache_worktrees`, `explain_hash`, `cache_verify`, `cache_stats`, `cache_gc`, `cache_summarize`), all green. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` clean. The workspace tests were not run.

## Tests that fail without the rule (C3, shown once by editing the code)

- Racy rule removed (`trusted` returns the digest whenever the stamp is equal): `stat.rs` fails 3 tests (`a_time_in_the_future_is_never_trusted`, `a_file_stable_for_under_two_seconds_is_not_trusted`, `recording_again_replaces_the_entry_and_the_change_is_known`) and `cache::tree::tests::a_file_hashed_within_two_seconds_of_its_last_change_is_read_every_time` fails. The differential test of `stat_cache.rs` stays green: a rewrite moves the change time, which no test can set, so a false hit needs two writes in one clock tick and no test can make that on purpose without a clock hook in the run. Said in NB-0116 N2.
- Listing rule removed (`listed_the_same_after` always true): `cache::tree::tests::the_listing_is_kept_only_when_...` fails, and in `stat_cache.rs` `a_restore_that_writes_a_gitignore_lists_again`, `a_hit_keeps_the_listing_and_a_miss_does_not` and `an_output_restored_by_a_hit_that_was_new_ignored_or_deleted_gives_the_same_keys` fail (keys differ, or the `verify` hook says the listing differs).
- The tests of `stat_cache.rs` and `stat.rs` were committed before the code and failed on the stub / old code (`a_restore_that_writes_a_gitignore_lists_again`, `a_hit_keeps_the_listing_and_a_miss_does_not` and the warm-trust test failed; the key-equality tests pass on the old code by construction, they guard the new one).

## Measured (C4)

Method of `docs/cache.md`: release build, `CODEBASE_CACHE_TIMING=1`, task `noop` (`run = "true"`) in every project, `--jobs 8`, a cold run (fresh `CODEBASE_HOME`), 3 s of rest (the 2 s rule), three warm runs; medians. This repository is a clone of this branch with `[tasks.noop] for = "*" run = "true" inputs = ["**"]` appended to `codebase.toml` (2,602 files, 330 tasks); the generated one is below (`inputs = ["src/**"]`). Old = commit `c84c286` built in a scratch worktree, same machine, same files.

| Repository | plan | warm run | keys | store reads | restores |
| --- | --- | --- | --- | --- | --- |
| this repository, after | 57 ms | 0.47 s (0.55, 0.41, 0.47) | 48 ms (10 %) | 12 ms | 3 ms |
| this repository, before | 73 ms | 6.4 s (6.43, 6.39, 6.64) | 5.65 s (88 %) | 18 ms | 5 ms |
| generated, after | 154 ms | 4.0 s (3.78, 4.18, 4.00) | 146 ms (3.6 %) | 114 ms | 27 ms |
| generated, before | 160 ms | 99.7 s (98.8, 99.7, 101.9) | 92.7 s (93 %) | 157 ms | 37 ms |

After only the stat cache and the kept listing (before the layout change) the same runs were 0.87 s with keys 0.32 s (37 %) here and 9.5 / 7.7 / 9.4 s with keys 4 to 5 s (about 50 %) on the generated repository: above the 15 % goal, which is why the layout change was made.

Cold run (fresh home, no stat cache): this repository 8.32 s before, 8.18 s after. Generated: before 106.9, 112.9, 115.7, 112.8, 112.9 s (mean 112.2); after 113.4, 119.3, 116.7, 121.5, 114.3, 114.6 s (mean 116.6, +3.9 %, inside the spread of the old runs; the last pair run alternately was +1.4 %). The cold run is the 2,000 process starts and a listing after each miss; its keys went from 3.9 s to 0.24 s.

Generator (outside the repository, `/tmp/m67/gen.py`):

```python
#!/usr/bin/env python3
# Generates the repository of MIS-0067 C4: 2,000 npm projects of 5 files each (package.json and
# four files under src/), a root package.json and a codebase.toml with one task `noop` for every
# project: 10,002 files, 2,000 tasks. Usage: gen.py <directory>
import os, subprocess, sys
root = sys.argv[1]
os.makedirs(root, exist_ok=True)
def put(path, text):
    full = os.path.join(root, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w") as f:
        f.write(text)
put("package.json", '{\n  "name": "generated",\n  "private": true,\n  "workspaces": ["packages/*"]\n}\n')
put("codebase.toml", 'schema = 1\n\n[tasks.noop]\nfor = "*"\nrun = "true"\ninputs = ["src/**"]\n')
for i in range(2000):
    p = f"packages/p{i:04d}"
    put(f"{p}/package.json", '{\n  "name": "p%04d",\n  "version": "1.0.0"\n}\n' % i)
    for j in range(4):
        put(f"{p}/src/f{j}.txt", f"project {i} file {j}\n" * 20)
env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1")
def git(*a):
    subprocess.run(["git", "-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", *a], cwd=root, check=True, env=env, stdout=subprocess.DEVNULL)
git("init", "-q"); git("add", "-A"); git("commit", "-q", "-m", "generated")
```

The measurement script is a loop: `sleep 3; codebase plan noop; CODEBASE_CACHE_TIMING=1 codebase run noop --jobs 8` (cold), `sleep 3`, then the same run three times, each with a fresh `CODEBASE_HOME` per repository and binary.

## Decided where the contract left room

- The stat file is keyed by the SHA-256 of the root path as `to_string_lossy` gives it, the same expression `cache stats` uses for a worktree.
- The clock for "when it was hashed" is read before the file is stat'd, so a file changed after that is never taken for stable.
- Entries are also trusted within a run (a tree let go and reopened after a miss gets the stat cache back), which is sound by the same rule; `off` in the test variable discards them.
- A failure to write the stat file is silent (it only skips work). No fsync: a torn or empty file is ignored by its checksum.
- `restoring` (hits restored whose end has not come) keeps the listing from being kept while two hits overlap, so a kept listing never lacks the files of a restore that already happened.
- C2's "forget the files already stat in the run" is done by clearing the whole `seen` map after a kept hit, as the contract says, rather than only the paths written.
- `docs/run.md` had no line saying the files are listed again; one clause was added about the saved stat cache.

## What I could not do or leave open

- The corpus dispatch (C3, last item) and the `soak` line: the orchestrator's.
- `work/flow-log.md`: not edited (the row needs the session and minute counts of the thread).
- The racy rule has no end-to-end test that fails without it (NB-0116 N2).
- `explain hash` and `cache verify` still read every file (outside `touches`), NB-0116 N3.
- The tests of `cache/tree.rs` were written with the code (they need the new API), and S2 and S3 are one code commit; NB-0116 N6.
- Other leftovers in `work/notebook/NB-0116-mis-0067-leftovers.md`.
