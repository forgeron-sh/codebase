# MIS-0046 review (reviewer, full lane, T2)

Reviewed sha: `5c8c347` (branch `claude/optimistic-ptolemy-frzxhv`), base `eec9341`. Coder commits: `2dc9510` (tests), `dabd3de` (fix), `2458e3d` (status, NB-0090), `5c8c347` (report).

## Verdict: not valid

One blocking finding.

**B1. `codebase update --abort` writes through the link that `update` skipped. This is not a race: it is the next command the update tells the owner to run.** Take the AC4 scenario: `POLICY.md` is a committed link to `../../outside/POLICY.md`, with the same content. Add any unrelated conflict, for example the owner set `indent = 3` in `tools.toml`. Run `codebase update --to base@v1.1.0 --to kit@v1.1.0`. It prints `skipped POLICY.md`, `1 conflict.`, then "Undo everything: `codebase update --abort`". Running `codebase update --abort` replaces the content of `outside/POLICY.md` with the 23 bytes `../../outside/POLICY.md`, the blob git holds for the link. Running `--continue` instead refuses with CBK-0422 ("POLICY.md (changed after the update wrote it)", which is false), and its fix text says to run `--abort`. So the owner has two ways out, and one of them writes outside the repository.

- Cause: `crates/codebase/src/update.rs:926` records every key of `file_changes` in the pending state (`migrated`), skipped paths included. `crates/codebase/src/pending.rs:741-763` (`restore`) then reads the file through the link and writes the committed blob with `write_file(&full, ...)`, which follows links. `--continue` also writes `codebase.lock`, `.codebase/answers.toml` and `codebase.toml` with `write_file` (`pending.rs:589-593`). `--handoff` writes `.codebase/update/conflicts/...` and `GUIDE.md` the same way (`pending.rs:732-734`).
- Why it blocks: the Objective says the command never writes a file through a link "for `new`, `add` and the writes of `update`", and the Constraints say "the same rule for the writes of `codebase update` (its transaction)". `--abort` and `--continue` end that transaction. As written, the Objective is false for `update`.
- The coder saw this (NB-0090, first point) but `pending.rs` is not in `touches`. AGENTS.md says that when a mission contract is wrong, the coder sets the mission `blocked` and asks the owner; the coder sent it to review instead. The fix needs the owner either to add `crates/codebase/src/pending.rs` to `touches`, or to narrow the Objective. The smallest code fix: leave skipped paths out of `state.paths` (and out of the conflicts), and route `restore`, `write_state`, `save`, the handoff writes and the final writes of `--continue` through `confined::write`.
- Before the change, `update` itself wrote the conflict markers through the link (checked with the `eec9341` binary). The fix moved the outside write from `update` to `--abort`; it did not remove it.

Everything else holds:
- The four MIS-0044 cases and the other new cases are closed when no other process is changing the tree (no race).
- On plain directories, the before and after runs give the same output, byte for byte.
- All 14 new tests fail on `eec9341`.
- The CI run is green.

## Command results

- CI: run `47160110196` (`ci`, full: `scope` said "verdict full") on `5c8c347df6ed`. The Linux `check` job (`144445145554`) succeeded: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and nextest 1428 tests run, 1428 passed, 10 skipped (plus 4 of 4 in a second binary). `tools-real` `47160111028` and `observe` `47160111022` succeeded. The macOS and Windows rows of the matrix are commented out in `.github/workflows/ci.yml:160-162`, so no CI run executes the Windows junction test (finding N4).
- I ran these myself, with `CARGO_TARGET_DIR` inside my worktree:
  - `cargo nextest run -p codebase --test write_through_links`, 5 times: 14 of 14 each time. Wall times 28 s (with the build), 0 s, 1 s, 1 s, 1 s; nextest times 0.49 s, 0.54 s, 0.60 s, 0.50 s, 0.65 s.
  - `cargo nextest run -p xtask --test socle`: 8 of 8 (AC2's `into_existing_keeps_the_owner_files_and_adds_the_missing_socle` is among them).
  - `cargo nextest run -p codebase -E 'binary(/update/) | binary(write_through_links) | test(confined)'`: 83 of 83.
- Replay on the old code: `write_through_links.rs` copied into a `git archive` of `eec9341`, with its own target directory. 0 of 14 pass. 13 fail on their assertions, and `a_fifo_in_the_way_is_skipped_not_read` fails by hitting its 60 s deadline. Every new check can fail.
- The tests commit compiles on its own: a `git archive` of `2dc9510` with its own target directory builds and runs the 14 tests, all failing as expected.

## Milestone table

| Line | Covering check | Holds |
|---|---|---|
| AC1, dangling `README.md` | `a_dangling_readme_link_is_kept_and_nothing_is_written_outside` (outside empty, link unchanged, one `skipped` line, socle created) | yes |
| AC1, `docs/assets` link | `a_linked_assets_directory_is_not_written_through` | yes |
| AC1, `docs` link | `a_linked_docs_directory_is_not_written_through` (outside has not even a directory) | yes |
| AC1, dangling `logo.svg` | `a_dangling_logo_link_is_kept_and_nothing_is_written_outside` | yes |
| AC2, plain `--into-existing` as before | `xtask --test socle` (8 of 8) and my differential below | yes |
| AC3, `add crate x` into a linked `crates` | `add_into_a_linked_crates_directory_writes_nothing_and_exits_1` | yes |
| AC4, `update` keeps a link and says so | `update_keeps_a_managed_file_that_became_a_link` | yes as written, but the Objective is false for `update` (B1) |
| Constraint, a parent two levels deep | `a_linked_parent_two_levels_up_is_not_written_through` | yes |
| Constraint, a FIFO in the way | `a_fifo_in_the_way_is_skipped_not_read`, `a_fifo_as_a_parent_is_skipped_and_the_rest_is_written` | yes |
| Constraint, `merge_regions` on a regular file only | `a_linked_merged_file_is_kept_and_its_target_is_not_merged` | yes (with no race) |
| Constraint, Windows junctions | `a_docs_junction_is_not_written_through` (`#[cfg(windows)]`) | never run (N4) |
| Constraint, tests fail on old code | my replay, 0 of 14 | yes |

## Attacks (outside the repository, real directories, links, FIFOs, git repositories, both binaries)

Scripts and results are in my scratchpad. The `new` binary is built from `5c8c347`, the `old` binary from `eec9341`.

1. **The MIS-0044 attacks B to E**, replayed by hand: link to an existing outside file, dangling `README.md`, `docs/assets` link, `docs` link, dangling `logo.svg`. With the new binary, nothing is written outside in any case: each path gets one `skipped` line and the existing link is `kept`. The 14 tests cover the same cases.

2. **Races.** A C program swaps a real entry and a link to `outside/` with `renameat2(RENAME_EXCHANGE)` in a tight loop (about 6,000 to 60,000 swaps per run) while the command runs. Counts are runs that wrote outside, out of runs:

   | Case | Mechanism | new | old |
   |---|---|---|---|
   | `new --into-existing`, the racer flips `docs` (a real empty directory) | new file `docs/ARCHITECTURE.md` | **15 / 200** created outside, reported as `Created ... (14 files)` with no `skipped` line | 117 / 200 |
   | `new --into-existing`, the racer flips `.gitignore` (a regular file, region merge) | in-place overwrite | **35 / 200**: `outside/victim` replaced by the merged `.gitignore`, reported as `merged .gitignore` | not run |
   | `update` to 1.1.0, the racer flips `tools.toml` | in-place overwrite | **22 / 300**: `Updated, no conflict.`, conform | not run |
   | `update` to 2.0.0, the racer flips `tools/lint` | new file `tools/lint/CHANGELOG.md` | **24 / 300**: `CHANGELOG.md` created outside | not run |
   | `add tool lint2`, the racer flips `tools` | new directory and file | **19 / 300**: 5 created `lint2/README.md` outside, 14 created only the `lint2/` directory outside (the error message then says "nothing was written") | not run |

   The exact window:
   - For a file that exists, the window runs from the `symlink_metadata` in `inspect` to `OpenOptions::truncate(true).open` (`confined.rs:192`), which follows a link at the last component and in every parent.
   - For a new file, `create_new` (`O_CREAT|O_EXCL`) refuses only a link at the last component. Each parent is resolved again at open time, so the window runs from the re-check in `parents` (`confined.rs:145-155`) to `create_new(true).open` (`confined.rs:190`). The `create_dir` calls in `parents` also follow a parent swapped after the previous check.
   - So `docs/cli.md:84` and the coder's report ("A new file is created with `create_new`, which refuses a link that appeared since the check"; "New files are safe") are wrong whenever a parent is swapped (N1). The fix narrows the window (15 vs 117 out of 200 for the same case) but does not close it. Closing it needs `openat` with `O_NOFOLLOW` on each component (`rustix` or `libc`), which the "no new dependency" constraint rules out. The racer has to be a process of the owner's user inside the owner's tree, so this does not block.

3. **Hard links.** `.gitignore` in the target is a hard link to `outside/ignore`: `new --into-existing` merges the blocks into it, and the outside file changes. `tools.toml` is a hard link to an outside file: `update` writes `indent = 4` into it. A hard-linked `README.md` is `kept`, not written. A hard link is a regular file inside the target, not a "link" in the mission's sense, and the old code did the same, so it is out of scope and does not block. It would be closed by writing through a renamed temporary file (as `write_atomic` already does), or by refusing `nlink > 1` (N2).

4. **`..`, absolute paths, backslashes, unicode.**
   - A layer file (a `path:` policy) named `docs\..\..\outside\bs.txt`: the tree loader turns it into `docs/../../outside/bs.txt`. The old binary wrote `outside/bs.txt`. The new binary prints `skipped docs/../../outside/bs.txt (the path is not inside the repository)` and exits 0.
   - A kind insert with `file = "../outside/ARCH.md"`: the old binary inserted the line into the outside file. The new binary prints a warning and leaves the file alone.
   - Through `segments()`, `/abs`, `a//b`, `./a` and `a/../../x` are all refused (unit test, and checked by reading).
   - `codebase add` names `../x`, `/abs`, `a\b`, `x/../../y`, `café` and `X` are all refused with CBK-0402 (`^[a-z][a-z0-9-]*$`), before and after the change.
   - The NFC and NFD forms of `café.md` from a layer give two distinct files on ext4. On a file system that normalises names (APFS), the second one would meet `Entry::File`, and a plain `new` would fail with "already exists". That is not a write outside (N5).
   - A layer path that leaves the repository is only a skip with exit 0. A policy that ships one is hostile and could be refused instead (N5).

5. **Case-insensitive names.** I could not run this: the kernel here refuses ext4 `casefold` and tmpfs `casefold`. By reading: `inspect` asks the file system with `symlink_metadata`, so on a case-insensitive file system `README.md` resolves to the entry `README.MD`. If that entry is a link, it is reported as a link and kept or skipped. If a parent `Docs` is a link, it is refused as `docs`. The decision does not compare names itself, so case does not open a bypass.

6. **Windows junction branch, read by eye.**
   - On Windows, `FileType::is_symlink()` from `symlink_metadata` is true for name-surrogate reparse points, which covers both `IO_REPARSE_TAG_SYMLINK` and `IO_REPARSE_TAG_MOUNT_POINT` (junctions). So a junction as a parent is refused, and a junction as the last component is `Link`. `dangling` uses `fs::metadata`, which follows the junction: correct.
   - The test uses `mklink /J`, which needs no privilege. But if `mklink` fails, the test returns `Ok(())`, and no CI job runs Windows (N4).
   - One gap by reading: `Path::new(relative).is_absolute()` is false for a drive-relative segment such as `C:x`. On Windows, `PathBuf::push("C:x")` replaces the whole path, so a layer file named `C:x/...` (possible in a `git:` policy) would be resolved against the current directory of drive C:, not the root. A segment with `:` also reaches an alternate data stream (`README.md:s`). Neither can be tested here (N3).

7. **The parts the coder did not do, rated against the Objective:**
   - `pending.rs`, `--abort`: **blocking** (B1). It writes outside with no race, as a direct result of a skipped path.
   - `--continue` reading through links: not blocking on its own, since it only reads. But it decides wrongly in two ways:
     - When the conflict is on a linked path, `--continue` reads the outside file, finds no marker and finishes ("✓ updated to base 1.1.0, kit 1.1.0"). The upstream change to `POLICY.md` is dropped without a word, though `update` had reported it as a conflict.
     - When the skipped path is only `updated`, `--continue` refuses with CBK-0422, which pushes the owner to `--abort` (B1).
     - Its writes of the lock, the answers and the contract (`pending.rs:589-593`) follow links if the owner turns one into a link between `update` and `--continue`. That part needs an action from the owner, so it does not block alone.
   - `write_state` and `--handoff` writing `.codebase/update/` with `write_file`: not blocking. `update` refuses before writing when `.codebase` is a link, so this is reachable only if `.codebase/update` itself is a link.
   - Is the Objective false as written for `update`? **Yes**, through `--abort` (B1).

8. **Plain directories, differential.** Both binaries ran with the same policy (the `eec9341` real layers, and the `eec9341` fixture layers with `rust`) on:
   - a plain `new`;
   - `new --into-existing` into a directory holding `README.md`, `.gitignore` and `docs/ARCHITECTURE.md`;
   - `add crate x`.

   stdout, stderr, exit codes, the file tree (type, mode, path) and the SHA-256 of every file are identical. No behaviour changed for plain directories.

## Process checks

- Tests came first: `2dc9510` (tests only) precedes `dabd3de` (fix), and `2dc9510` compiles and runs on its own. The two unit tests in `confined.rs` came with the fix, which is acceptable for a new module.
- No existing test was changed by the coder's commits. The change to `update_shop.rs` in the range comes from MIS-0043.
- The mission file changed only in `status` and `Log`. No decision was edited.
- No dependency added. The `Cargo.lock` and `crates/codebase-update/Cargo.toml` changes in the range belong to MIS-0043.
- `touches`: `crates/codebase/src/scaffold/confined.rs` is a new submodule of `scaffold.rs`. It is not listed literally, and the report does not name it as outside `touches` (N6).
- No secret in the diff. `examples/` changed only through the MIS-0043 commits.
- Inconsistent output, already noted by the coder: `updated POLICY.md (no local changes)` followed by `skipped POLICY.md` for the same path.

## Notebook candidates (non-blocking)

- N1. `docs/cli.md:84` and the module doc of `confined.rs`: say that a parent swapped for a link between the check and the open is followed for new files as well, not only for files that exist (measured: 15 / 200 `new`, 24 / 300 `update`, 5 / 300 `add`).
- N2. Hard links: in-place writes (region merge, `update`) change a file outside that shares the inode. Write through a temporary file and a rename, or refuse `nlink > 1`.
- N3. Windows: reject a segment containing `:` (drive-relative `C:x`, alternate data streams) in `segments()`.
- N4. The junction test never runs: there is no Windows runner in `ci.yml`, and the test passes silently when `mklink /J` fails.
- N5. A layer path that leaves the repository (`docs/../../x` after the backslash conversion) could be an error that names the layer, not a skip with exit 0. NFC and NFD duplicate names collide on normalising file systems.
- N6. Name `scaffold/confined.rs` in `touches`, or say in the report that a new module was added outside the listed paths.
- N7. `--continue` after a conflict on a skipped (linked) path finishes and drops the upstream change without a word. A skipped path should leave the conflict list (NB-0090, second point).
