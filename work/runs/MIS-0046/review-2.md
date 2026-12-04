# MIS-0046 review, round 2 (fresh reviewer, full lane, T2)

Reviewed sha: `1e10ce4` (branch `claude/optimistic-ptolemy-frzxhv`). Fix round base: `1b191c4`. Fix round commits:
- `0863e2a`: tests
- `95cbab1`: skipped paths out of the state
- `e1299b9`: `pending.rs` writes through `confined`
- `bb38074`: `:` segment, docs
- `8e46977`: clippy type alias
- `1e10ce4`: report, NB-0090

This is round 2 of 3.

## Verdict: valid

B1 from round 1 is closed. I checked it from my own scenario, written from scratch outside the repository with real git repositories and both binaries. No new blocking finding.

## CI

Run `47209174761` (`ci`, job `scope` says "verdict full") on `1e10ce4` succeeded. Job `check` `144621832557`:
- `cargo fmt --check`: passed.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- nextest: 1435 run, 1435 passed, 10 skipped. Then 4 of 4, 1 of 1 and 1 of 1 in the later binaries.

Run `tools-real` `47209174856` succeeded. Run `observe` `47209175032` was still in progress when I checked; it does not run the suite.

I also ran these myself, with `CARGO_TARGET_DIR` inside my worktree:
- `cargo nextest run -p codebase --test write_through_links`, 5 times in a row: 20 of 20 each time. Wall times 1.64 s, 1.55 s, 1.81 s, 1.57 s, 1.51 s. Nextest times 1.18 s, 1.09 s, 1.38 s, 1.14 s, 1.08 s.
- `cargo nextest run -p xtask --test socle`: 8 of 8. This includes AC2, `into_existing_keeps_the_owner_files_and_adds_the_missing_socle`.
- `cargo nextest run -p codebase -E 'binary(/update/) | test(confined)'`: 70 of 70. That covers `update_abort` 7, `update_continue` 7, `update_handoff` 9, `update_shop` 6, `update_cli` 8, `update_edges` 6, `update_migrations` 6, `update_tools` 3, `update_dry_run` 2, `check_update` 13, and 3 `confined` unit tests.

## The new checks on the code before the fix

- **The final test file on the old code.** I copied the final `write_through_links.rs` into a `git archive` of `1b191c4` (the fix round base), with its own target directory in my scratchpad. 14 of 20 pass: those are the round 1 tests. The 6 new tests fail, each on its own assertion:
  - `a_conflict_on_a_skipped_link_is_not_left_pending`: line 748.
  - `a_linked_state_directory_stops_the_update_before_any_write`: line 783.
  - `a_skipped_path_is_not_in_the_pending_state`: line 664.
  - `abort_does_not_write_through_a_link_the_update_skipped`: "the target of the link is not written".
  - `continue_does_not_count_a_skipped_link_as_changed`: line 708. Its output shows the false CBK-0422 on `POLICY.md`.
  - `continue_does_not_write_the_lock_through_a_link`: "the target of the link is not written".
- **The tests commit on its own.** A `git archive` of `0863e2a` compiles on its own and runs 23 tests. 7 fail: the 6 above, plus `scaffold::confined::tests::a_segment_with_a_colon_is_refused`. This matches the coder's table.

## 1. B1 from my own scenario

**Setup.** My script `lib.sh` writes everything under my scratchpad, outside the repository:
- the policy git repository, built from `tests/fixtures/update/cli/v1.0.0`, `v1.1.0` and `v2.0.0`, tagged;
- `codebase new demo` with layers `base` and `kit`, `add tool lint`, then `git init` and a commit;
- `POLICY.md` replaced by a committed link to a file outside the repository, `../../outside/POLICY.md`, with the same content;
- a committed `indent = 3` in `tools.toml`, the unrelated conflict;
- then `update --to base@v1.1.0 --to kit@v1.1.0`.

**The check.** After each command I took a fingerprint and compared it with the one from before `update`. The fingerprint holds:
- the type, path, link target and size of everything under `outside/`;
- the SHA-256 of every file under `outside/`;
- every link in the repository with its target.

`UNCHANGED` means byte for byte the same.

**Link to a file outside, ended with `--abort`.**

| Command | Output | Outside and link |
|---|---|---|
| `update` | `skipped POLICY.md (it is a symbolic link ...)`, `1 conflict.`, exit 1 | UNCHANGED |
| state | `paths` = AGENTS.md, SUPPORT.md, tools.toml; `allowed` = `conflicts` = tools.toml; no sidecars. `POLICY.md` is absent from all four lists. | |
| `update --status` | `Conflicts left: 1`, tools.toml only, exit 0 | UNCHANGED |
| `update --handoff` | wrote `GUIDE.md` and `conflicts/`, exit 0 | UNCHANGED |
| `update --abort` | `Update undone: 6 paths ...`, exit 0, clean `git status` | UNCHANGED |

On the round 1 code (`1b191c4`), this `--abort` replaced the outside file with the link blob, as round 1 reported. The test `abort_does_not_write_through_a_link_the_update_skipped` is the same scenario, and it fails there on that assertion (see above). I did not rerun my script against `1b191c4`.

**Link to a file outside, ended with `--continue`.**
- `update`, `--status` and `--handoff`: the same results as above, all UNCHANGED.
- `tools.toml` resolved by hand, then `--continue`: `✓ updated to base 1.1.0, kit 1.1.0 · codebase check: conform`, exit 0, UNCHANGED.
- The link is still a link. There was no false CBK-0422.

**`POLICY.md` a link to a directory outside** (`outside/pdir`, holding a file).
- `update` does not classify the path as `skipped`. It reports `conflict POLICY.md (removed here, changed upstream)`, writes `POLICY.md.upstream` in the repository, then fails: `cannot read .../POLICY.md: Is a directory`, exit 1, with no state written.
- `--status` says "No update in progress". `--handoff`, `--abort` and `--continue` refuse with CBK-0420.
- Outside and the link: UNCHANGED at every step.
- The `eec9341` binary behaves the same way, so this is older than the mission (N1 below).

**`POLICY.md` a dangling link.**
- `update`: `conflict POLICY.md (removed here, changed upstream)`, plus a `POLICY.md.upstream` sidecar. `POLICY.md` is in the state, which is correct: it was not skipped, nothing is written to it.
- `--status` and `--handoff`: UNCHANGED.
- `--abort`: prints `skipped POLICY.md (it is a symbolic link to nothing, kept as it is ...)`, `Update undone: 7 paths`, UNCHANGED.
- `--continue`: refuses with CBK-0421 until the `.upstream` sidecar is deleted, UNCHANGED.
- With the `eec9341` binary, the same `--abort` **created `outside/missing.md`** (24 bytes, the link blob) through the dangling link. So the new `restore` check closes a second instance of B1, not only the one from round 1.

**`.codebase/update` itself a link.**
- **Committed as a link to `outside/st`.** `update` refuses: "`.codebase/update/state.json` cannot be written: `.codebase/update` is a symbolic link ...; nothing was written". Exit 1. `git status` is clean, `outside/st` is empty, and `--status` says no update.
- **Swapped for a link after `update` stopped.** I moved the real directory to `outside/st` and linked to it. `--handoff`, `--abort` and `--continue` each refuse with the same message, exit 1, UNCHANGED.
- `--status` reads the state through the link and prints it, exit 0, UNCHANGED. It only reads, as `docs/cli.md` says.

## 2. `update` on plain files is unchanged

Each scenario ran in the same scratch path, first with the `eec9341` binary, then with the `1e10ce4` binary. Git dates were fixed. For each run I compared:
- stdout and stderr;
- the file tree, with type and mode;
- the SHA-256 of every file except `state.json`;
- `git status`.

| Scenario | Result |
|---|---|
| clean update to 1.1.0 | identical, 43 lines |
| clean update to 2.0.0, with migrations | identical, 47 lines |
| `tools.toml` conflict, then `--abort` | identical, 70 lines |
| conflict, resolved by hand, then `--continue` | identical, 79 lines |
| conflict, `--handoff` (the `GUIDE.md` text compared too), then `--continue` | identical, 154 lines |

The existing shop update scenarios (`update_shop`, 6 tests) and every other `update_*` binary pass, as listed above.

## 3. `--abort` on a path that was a committed link

The coder said by reading that `--abort` likely restores a committed link as a regular file. Confirmed, and it is older than this mission.

**Scenario.** `POLICY.md` is a committed dangling link. `update` stops on "removed here, changed upstream", which puts the path in the state. The owner then deletes `POLICY.md` and its `.upstream` sidecar, and runs `--abort`.

**Result.** `--abort` writes `POLICY.md` back as a **regular file** whose content is the link target text. `git status` shows ` T POLICY.md`. The closing line says "Not part of the update, left as they are: T POLICY.md", which is misleading.

**Older than the mission.** The `eec9341` binary does exactly the same.

**Not blocking.** It writes inside the repository only, never outside. It needs the owner to delete the path first. The Objective is about writes through a link, not about restoring a link's type.

The other way to get a committed link into the state, an uncommitted replacement of the link by a file, is refused by `update` with CBK-0414 (dirty tree) on both binaries. Already in NB-0090 (last point).

## 4. The `:` segment refusal

- **No such name today.** No path under `layers/`, `shapes/`, `tests/fixtures/` or `examples/` contains `:`. Kind names are limited to `^[a-z][a-z0-9-]*$` and project names to `^[a-z][a-z0-9-]{1,40}$`, so no rendered path can carry a `:` either.
- **`a:b` is refused on Linux too, on purpose.** The refusal applies on every system, so a layer behaves the same everywhere (`confined.rs` doc, `docs/cli.md`). No official layer uses such a name, so nothing legitimate is refused today.
- **Every official shape and layer, before and after.** For each shape (`simple`, `rust-workspace`, `polyglot-monorepo`) and each set of extra layers (none, `ts`, `rust`, `ts` and `rust`), 12 combinations, I ran:
  - `codebase new <name> --shape <shape> --policy path:<copy of layers and shapes> --defaults`;
  - `add app web`, `add package lib` and `add crate core` in the result;
  - `new --into-existing` into a plain directory that already holds `README.md`, `.gitignore` and `docs/ARCHITECTURE.md`.
- **Comparisons.**
  - (A) The `eec9341` `layers/` and `shapes/`, with the `eec9341` binary and the `1e10ce4` binary: log (198 lines) identical, tree with modes and hashes (1823 lines) identical.
  - (B) The current `layers/` and `shapes/`, with the `1b191c4` binary and the `1e10ce4` binary: log and tree identical. A comparison was needed here because the `eec9341` binary cannot read the current `rust` layer: its `layer.toml` uses `toml_paths`, which comes from MIS-0043.
  - No `skipped` line in any run.
  - The 6 `add ... exit=1` are the same on both sides: a kind that the shape's layers do not have.

## 5. The two changed tests

**`a_skipped_path_is_not_in_the_pending_state`** (written in `0863e2a`, changed in `95cbab1`).
- **Before:** `!state.contains("POLICY.md")` on the raw JSON text.
- **After:**
  - The test parses the JSON and collects every path named in `allowed`, `conflicts`, `sidecars` and `paths[].path`.
  - It asserts that none starts with `POLICY.md`, so a `POLICY.md.rej` or `.upstream` sidecar counts too.
  - It adds an assertion that `tools.toml` is listed.
- **Is the property weakened? No.**
  - The old assertion could never pass: `pending.answers` holds the hash of every rendered file, `POLICY.md` included, and that is intended.
  - The four lists are exactly the fields that `--abort` (`pending.rs:820-825`) and `--continue` (`pending.rs:508-513`, `289`, `405`, `414`) read to decide what to write or check. `start`, `layers`, `pending` and `findings` name no path that is written.
  - The new `tools.toml` assertion makes the test stronger: an empty state cannot pass it.
  - It still fails on the old code (line 664, above).

**`linked_policy`** (`8e46977`). Only its return type got a name (`type Linked = ...`) for `clippy::type_complexity`. No assertion and no setup changed.

The other new tests are unchanged since `0863e2a`. The coder states that the link target of `a_linked_state_directory_stops_the_update_before_any_write` was corrected before the commit. The committed version fails on the old code on its own assertion (line 783).

## 6. The claims of `docs/cli.md`

Each claim, checked against the code and my runs:

| Claim | Holds | Evidence |
|---|---|---|
| A skipped path: its conflict is not counted, it is left out of the pending state, `--abort` does not restore it, `--continue` does not look at it | yes | B1 scenarios; `update.rs` conflict filter and `written` and `migrated` filters; the 4 lists |
| `update` stops before writing anything when `codebase.toml`, `codebase.lock`, `.codebase/answers.toml` or `.codebase/update/state.json` cannot be written | yes | committed `.codebase/update` link: clean `git status`, nothing outside. `require` runs before `apply`. |
| `--abort` leaves a link, or a path below one, as it is with a `skipped` line | yes | dangling variant |
| `--continue`, `--abort` and `--handoff` refuse when `.codebase/update/` is reached through a link | yes | swapped-link runs. `--status` is not named and only reads. |
| `--continue` refuses when one of the three bookkeeping files is a link; `--handoff` refuses when `conflicts/` or the guide is one | yes, by reading | `confined::require(&root, &BOOKKEEPING)` before any write. `try_handoff` inspects `CONFLICTS_DIR` (only `Absent` or `Directory` are accepted) and requires `GUIDE_FILE` before `remove_dir_all`. The coder's lock test covers `--continue`. |
| `:`, `..`, `.`, an empty segment or a backslash is never written | yes | `segments()`; unit test |
| The guarantee holds when no other process changes the tree; a swapped parent is followed for new files as well as existing ones; `create_new` refuses a link only at the last component | yes | my own race, below |
| Hard links are written in place | yes | round 1 attack 3; `confined::write` opens an existing regular file with `truncate` |
| Reads through links are unchanged | yes | `--status` and `update`'s merge read through links (the `Is a directory` error in N1) |

**My own race.** A Python racer swaps `docs` (an empty real directory) and a link to `outside/` with `renameat2(RENAME_EXCHANGE)`, while `new --into-existing --shape simple` runs:
- the `1e10ce4` binary wrote outside in 0 of 100 runs, 3 of 300 and 4 of 300;
- in the last batch, 1 run created `outside/assets/logo.svg`, and 3 created only the directory `outside/assets`;
- the `eec9341` binary wrote outside in 48 of 100 runs.

This confirms the documented race for a new file. The figures quoted in `docs/cli.md` (15 / 200, 24 / 300) are the round 1 measurements with a faster C racer and are quoted as such. The doc names the opened file only; it does not say that a missing parent directory can also be created outside by `create_dir` (N2).

## Scope and process

- **Files changed.** `1b191c4..1e10ce4` changes only:
  - `pending.rs`, `scaffold.rs` and `scaffold/confined.rs`;
  - `update.rs` and `tests/write_through_links.rs`;
  - `docs/cli.md`;
  - the mission (one Log line), NB-0090 and `fix-round-1.md`.
  
  All are in `touches` as widened by the orchestrator.
- **Rules.** No decision was edited. No dependency was added: `Cargo.lock` and the `Cargo.toml` files are unchanged. No attribution lines.
- **Fix round requests.** Every one of the orchestrator's 5 points is done:
  1. skipped paths are out of the pending state and out of the conflicts;
  2. `restore`, `write_state`, `save`, the handoff writes and the final writes of `--continue` go through `confined`;
  3. the docs and the module doc of `confined.rs` state the race;
  4. a segment with `:` is refused;
  5. the report says that `confined.rs` is a new module.
- **`scaffold::write_file` removed.** It is gone and no caller is left (the build passes).
- **Out of scope, untouched.** Hard links, the race itself, and the Windows runner.

## Notebook candidates (non-blocking)

- **N1. A link to a directory in place of a managed file.** `POLICY.md` a link to a directory makes `update` print a conflict, write `AGENTS.md`, `SUPPORT.md` and `POLICY.md.upstream`, then fail on `cannot read POLICY.md: Is a directory`, with no pending state. `--abort` then refuses with CBK-0420, and the owner must clean up with git. Nothing is written outside. The `eec9341` binary does the same. The path should be classified as `skipped` (it is a link) before it is read.
- **N2. The race paragraph of `docs/cli.md`** could add that `create_dir` of a missing parent follows a swapped component too, so an empty directory can be created outside (3 of my 4 hits).
- **N3. A skipped path's hash in `answers.toml`.** After `--continue`, `.codebase/answers.toml` records the v1.1.0 hash of a skipped `POLICY.md`, though the file was not written. The next update will see the owner's file as changed locally and merge against the new base, so the upstream change of the skip is lost without a further trace. This adds to the NB-0090 point "a conflict on a skipped path is dropped".
- **N4. `--abort` and a committed link (point 3).** It writes a regular file holding the link target, and its last line says "Not part of the update, left as they are: T POLICY.md", which the update itself caused. Older than the mission; already in NB-0090.
