# MIS-0054 review, round 2 (full lane)

Reviewer: fresh session, never the coder, never the round 1 reviewer. Reviewed sha: `8991db8` (head of `claude/optimistic-ptolemy-frzxhv`; fix round commits `0a1a875` tests, `3d11498` code, `e4d06b3` docs and N4 tests, `8991db8` report). Previous review: `review.md` (round 1, sha `9035076`). Date: 2026-12-04. Nothing was pushed.

## Verdict: not valid

B1 (lossy UTF-8) and B2 (submodules) are fixed for the cases they named, from my own repros with the built binary and real git repositories. The fix itself introduced one new blocking defect, B3: a file whose name is not valid UTF-8 and that is selected by nothing makes the file sorted immediately before it keyless, with a reason that names that other, valid, file. It is a regression of a valid state (a key becomes "no key") and the reason printed is false. It is conservative (no false hit), the fix is one line, and it is inside `touches`. Everything else is non-blocking.

- B3. `codebase_vcs::list_files` marks the wrong entry as `non_utf8` when it deduplicates (details below).

This is round 2 of at most 3.

## Command results (my own, `CARGO_TARGET_DIR` outside the repository, `CARGO_PROFILE_DEV_DEBUG=0`, cleaned at the end)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | ok |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| `cargo nextest run --workspace --locked --no-fail-fast` (the coder had not re-run it after the clippy-only edit) | 1712 run, 1712 passed, 11 skipped, 141.4 s |
| `cargo xtask shop --check` | ok |
| `cargo deny check` | advisories, bans, licenses, sources ok (the same two `unused-wrapper` warnings as in round 1, not new) |
| `cargo xtask lint-selftest` | passed, the four cache and prost cases among them |
| `codebase check` (this repository) | conform, 0 errors, 0 warnings, 1 info (CBK-0340, `no-secrets` is a delegate rule), 16 rules |

gitleaks is not installed in this session, so `codebase check --strict --delegates` was not run. The diff of the round contains no key or token shape (grep). No em dash in the diff of the round or in this review.

## Round 1 findings, re-verified from my own repros

Method: `repo-basic` copied into fresh git repositories (`GIT_CONFIG_GLOBAL=/dev/null`, `core.autocrlf=false`), `env -i`, the built binary, `explain hash ... --platform linux-x64-gnu`, real submodules added with `git submodule add` from a second local repository with two commits, the commit moved by checking out the other one and committing the gitlink.

### B1, bytes that are not UTF-8

| Attempt | Result |
| --- | --- |
| Tracked `app/src/bad\xff.ts`, `app#build` | no key, CBK-0601, "app/src/bad\u{FFFD}.ts cannot be read: its name is not valid UTF-8" (the shown name has U+FFFD, as documented) |
| The same file untracked | the same |
| A directory `app/src/d\xff/x.ts` | no key, CBK-0601, UTF-8 |
| `lib/src/bad\xff.ts` (dependency project of `app`) | `lib#build` CBK-0601; `app#build` and `app#test` CBK-0603 (they need `lib#build`); `core#build` keeps its key |
| `core/src/bad\xff.ts` | `core#build` CBK-0601; `lib`, `app` CBK-0603 |
| Non-UTF-8 name ignored by `.gitignore` under a selected glob | all keys identical to the base |
| Non-UTF-8 name at the repository root, selected by nothing | identical to the base |
| Non-UTF-8 name in `app/docs`, tracked or untracked, selected by nothing | identical to the base in this position, but see B3 for the position where it is not |
| A valid file named with a literal U+FFFD in `app/docs` | identical to the base |
| `BUILD_MODE=a\xff`, `a\xfe`, `a`, `a\xef\xbf\xbd` and unset | five distinct keys (`bfbf218d`, `c5b263d5`, `a9ac617c`, `3b84cf88`, `07e427fa`); `a\xff` against `a\xfe` is fixed |
| Symlink `app/src/lnk` to `tgt\xff` | no key, CBK-0601, "the target of the link is not valid UTF-8" |
| Symlink to `tgt\xff` in `app/docs`, selected by nothing | identical to the base |

The `hashed` value of a valid UTF-8 string keeps its key: the five-value run above and the unchanged goldens (below) agree, and the coder's test asserts the same JSON for `release`.

### B2, submodules

| Attempt | Result |
| --- | --- |
| Submodule at `app/src/sm`, reached by `src/**`, commit one and commit two | `app#build` and `app#test` no key, CBK-0601, "a submodule is selected: app/src/sm; schema 1 does not read the commit of a submodule", in both states; `core`, `lib` keep their key |
| Submodule at `lib/vendor/sm` (a dependency project of `app`, not selected by `lib`) | `lib#build` keeps its key; `app#build` no key CBK-0601 "a file of the project lib, which app depends on, cannot be read: lib/vendor/sm: a submodule"; `app#test` CBK-0603 |
| Submodule at `core/src/sm` | `core#build` CBK-0601; `lib`, `app` CBK-0603 |
| Submodule at `app/docs/sm` (selected by nothing) | all keys identical to the base, before and after the commit moves |
| Submodule at `vendor/sm` (repository root, selected by nothing) | all keys identical to the base, before and after the commit moves |
| The gitlink named by a literal input (`src/sm`) | no key, CBK-0601, both commits |
| An input glob that reaches only inside the submodule (`src/sm/**`) or a literal inside it (`src/sm/f.txt`) | still keyed, key identical to the one without the submodule and across the move; only the CBK-0602 warning "matched no file" is printed. See N11 |

The reason strings, the CBK codes and `docs/cache.md` agree: CBK-0601 for a selected unreadable name, link target, or submodule, and for a dependency project holding one; CBK-0603 for a task that needs a keyless one; CBK-0602 stays the glob warning. DEC-0060 6 lists four keyless reasons; the two new ones (a submodule, a name that is not text) are cases of "a selected file that cannot be read" and of "never guesses an input", but the dependency-project case reaches wider than the list (see N12).

## Blocking finding

### B3. A file whose name is not UTF-8 poisons its predecessor in the listing

`crates/codebase-vcs/src/files.rs`, end of `list_files`:

```
files.dedup_by(|later, first| {
    first.non_utf8 |= later.non_utf8;
    later.path == first.path
});
```

`dedup_by` calls the closure for every adjacent pair, not only for equal paths. The OR is done before the path comparison, so the entry just before any non-UTF-8 name inherits its flag, whatever its path. `DiskTree` then reports the innocent file as `Unreadable("its name is not valid UTF-8")`.

Repro (`repo-basic`, nothing else changed): create `app/package.json\xff`, tracked or not. `app/package.json` is the manifest of `app` and sorts just before it. Before the round the key of `app#build` was `07e427fa...`; now:

```
app#build
  no key (CBK-0601): app/package.json cannot be read: its name is not valid UTF-8
```

`app/package.json` is valid and the new file is selected by nothing. The same with a file of `src/**`: a non-UTF-8 name that sorts right after `app/src/util.ts` gives "app/src/util.ts cannot be read: its name is not valid UTF-8"; a selected-file test shows it even more simply: `app/src/bad\xff.ts` makes `app#test` report "app/scripts/gen.sh cannot be read" (gen.sh is the file before it in the sort order and is selected by `scripts/*.sh`). `shared/config.json\xff` makes `core#build` blame `shared/config.json`, a literal input.

Consequences: a task loses its key because of a file it does not select (the unselected non-UTF-8 name of B1 is meant to leave keys unchanged), and the reason names a file that is fine, which sends the user to the wrong place. Nothing is falsely hit: the failure is on the safe side. The tests missed it because the one `codebase-vcs` test has a single non-UTF-8 name that sorts first (`bad\u{FFFD}.txt` before `ok.txt`), and no `explain_hash` test puts a non-UTF-8 name that no task selects next to a selected file.

Fix direction (the coder decides): set the flag only when the paths are equal, for example `if later.path == first.path { first.non_utf8 |= later.non_utf8; true } else { false }`. Tests first: a `codebase-vcs` test with a valid name followed in the sort order by a non-UTF-8 one (the valid one must stay `non_utf8 == false`), and an `explain_hash` test with an unselected non-UTF-8 name next to a manifest or a selected file whose keys must equal the keys without it.

## Checks of the round

- Keys of valid states did not change. The fix round touches no file of `tests/`, `schema/`, `crates/codebase-cache/` (so the corpus `tests/fixtures/cache/key-schema-1/` and the encoder are untouched), nor `crates/codebase/src/plan.rs`, `exec.rs` or `run/` (`git diff 9035076..HEAD --name-only` lists: `.gitleaks.toml` from the orchestrator's merge, `codebase-vcs/src/files.rs`, `codebase-vcs/tests/files.rs`, `cache/gather.rs`, `cache/tree.rs`, `explain_hash.rs`, `docs/cache.md`, the two run documents). The goldens `tests/expect/cache/repo-*.json` pass byte for byte in my full nextest run (`the_json_of_every_fixture_equals_its_expected_file_byte_for_byte`), the schema validation too.
- `plan` and `run` outputs. The round changes none of their source files. I compared 32 invocations (`plan` text and JSON, `--platform`, `--affected --base HEAD`, `--help` of `plan` and `run`, on the four fixtures; some answer with an error because a fixture has no task of that name) between a build of the round 1 head and this head, stdout, stderr and exit code: 0 differences. The round 1 review compared 84 commands of round 1 against the base of the mission (`93515c4`): 0 differences. I did not rebuild the base for this round.
- Library rules: the added lines of `codebase-vcs/src` and `codebase/src` contain no `unwrap`, `expect`, `panic!`, `unsafe` or indexing (grep; the two matches are function signatures with `&[u8]`). `get(..)` is used for slicing in `staged`. clippy `-D warnings` is clean.
- Tests before code: `0a1a875` (tests) comes before `3d11498` (code). `0a1a875` does not compile in `codebase-vcs` on its own: its `tests/files.rs` builds `ListedFile { non_utf8: false }` and calls `.non_utf8` before the field exists (N13). The `explain_hash` tests of that commit compile.
- New tests on the old code (round 1 code `98c3a4b`, the round 2 `explain_hash.rs`, own target directory): 6 of the 44 fail there: selected file name, `hashed` value `a\xff` against `a\xfe`, link target, dependency project file name, submodule under a selected glob, submodule in a dependency project. The seventh new test (submodule outside every selected path) passes on the old code, as it should (it asserts that nothing changes). So the new checks fail where they should.
- N4 and N5 are what they claim. N4: with `toolchain` forced to zero in `gather.rs` (scratch copy), `the_identity_of_a_tool_changes_the_key` now fails (it did not in round 1) next to the golden comparison; with `cwd` forced to empty, `the_command_and_the_working_directory_change_the_key` now fails (it did not) next to the golden comparison. Both mutations were applied to a copy outside the repository. N5: `CODEBASE_BLESS` is gone from the comparison test; `write_the_expected_files` is `#[ignore]` and writes only when asked.
- Changed existing tests, read with their lines: the two N4 additions are new assertions, nothing weakened. The round's own dependency tests were changed after their commit as the coder says (`app#build` asserts CBK-0603, not CBK-0601, because it needs `lib#build`); that is the right answer and is what the binary prints. The comparison test lost its `CODEBASE_BLESS` branch, nothing else. No assertion on a sensitivity was dropped.
- `touches`: every file the round changed is inside it. No decision or mission contract edited. `examples/` unchanged.
- The report's claim "1712 passed ... before the last clippy-only edit" is true of my run on the final head: 1712 passed.
- API: `ListedFile` gained a public field (`non_utf8`), constructed in the tests of `codebase-vcs` and inside the crate only; the field is the one a caller must read, and `path` for such an entry is documented as naming no file. A caller that ignores the flag gets the lossy path, which names no file: the rule now lives in one place (`DiskTree`), but any new reader of `list_files` has to know it (N14).

## What depends on macOS or Windows

Unchanged from round 1 (N3 there): the UTF-8 tests are `cfg(unix)` (a non-UTF-8 name cannot be made elsewhere), and no job runs on macOS or Windows while their matrix entries are commented out. The submodule tests are not `cfg(unix)`; they use `protocol.file.allow=always` and run wherever CI runs them. Windows reads `git ls-files` bytes as UTF-8 in practice (names are UTF-16 on disk), so `non_utf8` should never be set there; not testable here.

## Notebook candidates (non-blocking)

New in round 2:

- N11. An input glob or literal that reaches only inside a submodule (`src/sm/**`, `src/sm/f.txt`) does not match the gitlink path, so the task keeps its key and the key does not change when the submodule commit moves; only CBK-0602 "matched no file" is printed. A user who selects files inside a submodule is told, but the key still ignores them. A task whose input entry has a literal prefix that passes through a gitlink path could be keyless (CBK-0601) with the same reason. Cheap to do in this fix round while B3 is fixed; not blocking because the warning is printed and the case needs an input that names a submodule's inside.
- N12. DEC-0060 6 lists four keyless reasons; the dependency-project rule (a project the task depends on holds a submodule or a name that is not UTF-8) makes tasks keyless that select none of those paths, wider than "a selected file that cannot be read". It is safe and documented in `docs/cache.md`; the decision text could name it at the next revision of DEC-0060, an owner call.
- N13. `0a1a875` (tests) does not compile alone in `codebase-vcs` (it uses the field the next commit adds). A stub in the tests commit would keep every commit buildable, as in round 1.
- N14. `list_files` returns a lossy `path` for a name that is not UTF-8, with a flag. Prefer returning raw bytes (an `OsString`) for the name and letting the caller decide, or at least `#[must_use]` on the flag. Any new reader of `list_files` (MIS-0055's store, `--affected`) must handle `non_utf8`.

Left from round 1 (unchanged, still open):

- N1. The executable bit on Unix comes from the disk, on Windows from the index; they disagree with `core.fileMode=false`, NTFS or vfat mounts and `git update-index --chmod`, so two systems can give different keys for the same commit. Prefer the index mode for tracked files everywhere.
- N3. J4's cross-system equality is asserted by tests that no job runs while `macos-15` and `windows-2025` are commented out; the `#[cfg(not(unix))]` code of `tree.rs` is compiled by no job, and a symlink fixture on Windows is missing. Re-enable the matrix and run `explain_hash` and `codebase-vcs --test files` first.
- N6. `hashed_values` is a second loop beside `declared_values`, which `run` uses; K2 asked for the run's own function. A test that compares the two on the same scopes would pin them. `explain hash` also prints a key for a contract with `[env] mode = "loose"`, which `codebase run` refuses: MIS-0055 must not key a task the run does not run.
- N7. S7 (`record`) was written with its tests in one commit, no failing-first state; J5 lives in the binary and runs on an in-memory tree, so the disk reading is not in that property.
- N9. `design/11` says `codebase-cache` uses "`sha2` and `prost`"; it also uses `serde`, `serde_json`, `schemars`. `Mutation` and `preimage_with` are public test hooks in the shipped crate (`#[doc(hidden)]`); a `cfg(test)` or a feature would keep them out.
- N10. Tracked-but-missing files are dropped from the key without a warning (documented). A warning of the CBK-0602 family naming a selected path that git lists and the disk lacks would help a user who wonders why a deleted file changed a key.
- Submodule keyed by its gitlink commit id: a new component, so a new `key_schema` and an owner decision (DEC-0060). The round makes such a task keyless, which is the safe default until then.

Closed from round 1: N2 (autocrlf line in `docs/cache.md`), N4 (toolchain and cwd tests, mutation-checked above), N5 (bless switch gone), N8 (platform id line in `docs/cache.md`).

## Rounds

Round 2 of at most 3. After B3 (and, if the coder takes it, N11) a third review is needed; it should re-run my B1, B2 and B3 repros: the three scripts are small (one repository copy, one non-UTF-8 name or one submodule, `explain hash`), and the test for B3 is the one described above.
