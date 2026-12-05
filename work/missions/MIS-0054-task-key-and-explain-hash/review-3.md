# MIS-0054 review, round 3 (full lane, the last allowed)

Reviewer: fresh session, never the coder, never the reviewer of rounds 1 and 2. Reviewed sha: `b8677f0` (head of `claude/optimistic-ptolemy-frzxhv`; fix round 2 commits `95a5647` tests, `a85414b` code, `b8677f0` report). Previous review: `review-2.md` (sha `8991db8`). Date: 2026-12-04. Nothing was pushed.

## Verdict: not valid

B3 (the `non_utf8` flag leaking to the previous entry) is fixed, from my own repros with the built binary and real git repositories, and B1 and B2 stay fixed. N11 is fixed for the one shape the coder tested (an input whose literal start is, or goes through, a gitlink path). The same bug class as B2 is still open for the shapes where a wildcard comes before the submodule's path: one blocking finding.

- B4. An input glob whose literal start is above a submodule and whose wildcards reach into it (`src/**/*.ts`, `**/*.ts`, `src/s?/f.txt`) keeps its key, the key does not change when the submodule's commit moves, and with `src/**/*.ts` not even a warning is printed. This is B2 of round 1 ("a selected path inside a submodule is left out of the key"), which DEC-0060 6 ("Schema 1 never guesses an input") forbids, and the round 2 fix for N11 covers only `submodule_under(literal_prefix)`.

This is round 3 of at most 3. Per `work/FLOW.md` and `work/prompts/reviewer-full.md` step 7, the mission is set `blocked` and the owner decides: either a small fix round 3 outside the flow's limit (the fix direction is below, one more rule and tests, inside `touches`), or the owner accepts the shape as a documented limit of schema 1. Everything else below is verified and clean.

## Command results (my own, `CARGO_TARGET_DIR=/tmp/claude-0/r3target` outside the repository, `CARGO_PROFILE_DEV_DEBUG=0`, cleaned at the end)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | ok |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| `cargo nextest run --workspace --locked --no-fail-fast` | 1717 run, 1717 passed, 11 skipped, 123.8 s (3 m 9 s wall with the build); matches the coder's count |
| `cargo xtask shop --check` | ok (exit 0) |
| `cargo deny check` | advisories, bans, licenses, sources ok (the same two `unused-wrapper` warnings as in rounds 1 and 2, not new) |
| `cargo xtask lint-selftest` | passed |
| `codebase check` (this repository) | conform, 0 errors, 0 warnings, 1 info (CBK-0340, `no-secrets` is a delegate rule), 16 rules |
| `key_vs_affected` (J5, 2,000 generated repositories, both directions) 5 times in a row | 4 tests, 4 passed each time: 11.3 s, 11.4 s, 11.6 s, 11.3 s, 11.5 s |
| `cargo nextest run -p codebase-cache` | 16 passed, 0.5 s |

gitleaks is not installed in this session, so `codebase check --strict --delegates` was not run. The diff of the round contains no key or token shape (grep). No em dash in the diff of the round or in this review.

## Round 1 and 2 findings, re-verified from my own repros

Method: `repo-basic` copied into fresh git repositories (`GIT_CONFIG_GLOBAL=/dev/null`, `core.autocrlf=false`), `env -i`, the built binary, `explain hash app#build app#test core#build lib#build other#build --platform linux-x64-gnu`, names written from Python as raw bytes, real submodules added with `git submodule add` from a second local repository with two commits (the gitlink moved between them). "SAME" means all five keys equal the keys of the untouched repository.

### B3, an unselected non-UTF-8 name next to other files (the round 2 blocker)

| Attempt | Result |
| --- | --- |
| Untracked `app/package.json\xff` (next to the manifest of `app`) | SAME |
| The same, tracked and committed | SAME |
| Untracked `app/srd\xff` (sorts right after the selected `app/src/...`, next to `app/scripts/gen.sh`) | SAME |
| Untracked `shared/config.json\xff` (next to the literal input) | SAME |
| Root `package.json\xff`, `package-lock.json\xff` (manifest and lockfile neighbours), `ci.env\xff` (the environment file), `codebase.toml\xff` | SAME for each |
| `app/docs/readme.md\xff`, a directory `app/docs/d\xff/f`, two names `z\xff` and `z\xfe` (the same lossy text) in `app/docs` | SAME for each |
| A valid file whose name holds a literal U+FFFD, in `app/docs` (`x\u{FFFD}`) and next to the manifest (`app/package.json\u{FFFD}`) | SAME for each |

Selected or depended-on non-UTF-8 names still give the key-less state of round 1, naming the right file: `app/src/util.ts\xff` gives `app#build` and `app#test` CBK-0601 "app/src/util.ts\u{FFFD} cannot be read: its name is not valid UTF-8"; `lib/package.json\xff` (a manifest of a project `app` depends on) gives `app#build` CBK-0601 naming `lib/package.json\u{FFFD}` and `app#test` CBK-0603; `lib/src/index.ts\xff` gives `lib#build` CBK-0601 and `app#build` CBK-0603. No message names a valid neighbour any more.

The fix is `files.dedup_by`: the flag is merged, and the later entry dropped, only when the two lossy paths are equal. I read the whole of `list_files` for the class (flags merged across entries, lossy paths compared or deduped, U+FFFD collisions):

- The sort is by lossy path; equal lossy paths are adjacent, so the dedup sees every pair it must. A non-UTF-8 name that shares its lossy text with a valid U+FFFD name, or with another non-UTF-8 name, collapses with it into one entry flagged `non_utf8`. Collapsing loses the second entry's mode and name, but the flag is OR-ed, so the surviving entry is keyless if selected and silent if not. My probes: `app/src/a\u{FFFD}` alone is keyed and its key follows its content (two contents, two keys, both differ from the base); with `app/src/a\xff` next to it both tasks are keyless (conservative, as the coder says); with `app/docs/q\xff` elsewhere the keys are those of the valid file alone. No false hit and no false miss of a valid state.
- `DiskTree::open` copies the flag per entry into a set keyed by that entry's own path and merges nothing (read).
- The stages of a conflict list one path up to three times; they have the same lossy path, so they collapse as before.

### B1 (bytes that are not UTF-8): still fixed

Selected name, directory name, dependency-project name and manifest: re-run above and in round 2's table, same answers. I re-ran, with the built binary, a `hashed` variable `BUILD_MODE` set to `a\xff`, `a\xfe` and `a`: three keys, all distinct (the round 2 five-value run still holds in the test suite, `explain_hash` passes). A link target `tgt\xff`: CBK-0601. The goldens pass byte for byte (below).

### B2 (submodules) and N11

| Attempt | Result |
| --- | --- |
| Submodule at `app/src/sm` (reached by `src/**`), commit one then two | `app#build`, `app#test` no key CBK-0601 in both; `core`, `lib`, `other` keep their key |
| Submodule at `lib/vendor/sm` (project `app` depends on) | `app#build` CBK-0601, `app#test` CBK-0603 in both commits; `lib#build` keeps its key |
| Submodule at `core/src/sm` | `core#build` CBK-0601; `lib#build`, `app#build`, `app#test` keyless; `other#build` keeps its key |
| Submodule at `app/docs/sm` and at `vendor/sm` (selected by nothing) | all five keys equal to the base, in both commits |
| N11: inputs `src/sm/**`, `src/sm/f.txt`, `src/sm*/**`, `src/[s]m/f.txt`, `src/{sm,x}/f.txt`, `/app/src/sm/f.txt`, `src/sm`, `src/**` | no key CBK-0601 "a submodule is selected: app/src/sm; ...", in both commits (a one-task repository, so that a build task selecting `src/**` does not hide the result) |
| An explicit exclusion of the submodule (`src/**` plus `!src/sm/**`, or `!src/sm`) | keyed, key identical across both commits: the user excluded it, acceptable |
| **`src/**/*.ts`, `**/*.ts`, `src/**/*.txt`, `src/**/f.txt`, `**/f.txt`, `src/s?/f.txt`, `src/*/*.txt`, with files under the submodule that the glob would match** | **keyed, key identical across both commits (`d0d531dd...` in both for `src/**/*.ts` and `**/*.ts`). `src/**/*.ts` and `**/*.ts` print no warning at all; `src/**/f.txt`, `**/f.txt`, `s?` and `src/*/*.txt` print only CBK-0602 "matched no file" (only when nothing else matches). See B4** |

## Blocking finding

### B4. A glob with a wildcard before the submodule still ignores the submodule's content

`crates/codebase/src/cache/gather.rs` (the new lines in `select`) and `crates/codebase/src/cache/tree.rs`, `DiskTree::submodule_under`. The check is made on `literal_prefix(glob)`: it answers only when that prefix is the gitlink path or goes through it. For `src/**/*.ts` the literal prefix is `app/src/`, which is above the submodule at `app/src/sm`, so the check says nothing; the gitlink path `app/src/sm` does not match `*.ts`, and the files inside are not listed, so they are not read.

Repro (outside the repository, one task `t` of kind `package`, `app` with `package.json` and `src/a.ts`, a submodule added at `app/src/sm` holding `f.ts` and `f.txt`, two commits; only the gitlink moves):

```
inputs = ["src/**/*.ts"]   commit 1: key d0d531dd...   commit 2: key d0d531dd...   (no warning)
inputs = ["**/*.ts"]       commit 1: key d0d531dd...   commit 2: key d0d531dd...   (no warning)
inputs = ["src/**/f.txt"]  commit 1: key d01cd322...   commit 2: key d01cd322...   (CBK-0602 only)
inputs = ["src/**"]        no key CBK-0601 in both     (the gitlink path matches: fixed in round 2)
inputs = ["src/sm/**"]     no key CBK-0601 in both     (N11, fixed in fix round 2)
```

Why it blocks: `**/*.ts` and `src/**/*.ts` are the ordinary shapes of an input. A task keeps its key (so a future cache would hit) while files its inputs name, which sit in a submodule, changed. That is the false hit of B2 in round 1, which that review found blocking and which `docs/cache.md` now claims to cover ("an input glob reaches the path of a gitlink, or names files under one"); the sentence is true of the shapes tested and false of these. DEC-0060 6 lists the keyless cases and ends "Schema 1 never guesses an input". In round 2 I put N11 in the notebook because a warning was printed; for `src/**/*.ts` it is not.

Fix direction (the coder decides, small, no new `key_schema`, no change to the key of any state without a submodule): treat a gitlink path as reached by an input entry when the entry's literal prefix is a directory prefix of the gitlink path (`app/src/` of `app/src/sm`) and the rest of the glob contains a wildcard that could descend (`**`, or enough `*`/`?` segments), the conservative rule being: any gitlink path that has the literal prefix of a non-excluded input glob as a path prefix, and is not itself excluded, makes the task keyless with the same CBK-0601 reason. Tests first, on a one-task repository, with a submodule under `src/` and the inputs `src/**/*.ts`, `**/*.ts` and `src/*/*.txt`, asserting no key in both commits; the existing "submodule selected by nothing leaves keys unchanged" test must stay green (`app/docs/sm` is not under the prefix of `src/**`).

Alternative for the owner: accept the shape and document it as a limit of schema 1 in `docs/cache.md` and DEC-0060 6, with a warning (a CBK-0602 sibling) when a project holds a submodule below the literal prefix of an input. This is a decision, not the reviewer's.

## Checks of the round

- Keys of valid states did not change. `git diff 2ac26ad..HEAD` (the whole of fix round 2) touches no file of `tests/`, `schema/`, `crates/codebase-cache/`: the golden corpus `tests/fixtures/cache/key-schema-1/`, the encoder, the schema and `tests/expect/cache/repo-*.json` are untouched and pass byte for byte in my full nextest run. The keys of `repo-basic` I printed (`core#build` `2850c3ae`, `lib#build` `50b75d1f`, `app#build` `1ef69d91`, `app#test` `631b5c2d`, `other#build` `68f34897`) are the same before and after every "SAME" case above.
- `plan` and `run` byte identical to main. I built `origin/main` (`36ebdb7`, which predates the mission's code) in its own worktree and target directory and compared it with this head on 194 invocations (`plan` and `run --dry-run` for six targets, text and JSON, with and without `--platform`; `plan --help`, `run --help`, `run <target> --help`, `plan` with no target), on the four `repo-*` fixtures and on this repository (no `run` there): stdout, stderr and exit code equal on 189. The 5 differences are the top-level `--help`, which gains exactly one line, `explain       Explain what Codebase decides: ...`: the new command, expected. No other output differs.
- Tests before code: `95a5647` (tests) comes before `a85414b` (code). `95a5647` compiles and runs on its own (I built it in a scratch worktree with its own target directory): no stub missing this time (N13 of round 2 does not recur).
- New tests on the old code (`95a5647`, the new tests on the code of `2ac26ad`, scratch worktree outside the repository, own `CARGO_TARGET_DIR`): 5 of the 6 new tests fail, as they should: `a_valid_name_before_one_that_is_not_utf_8_is_not_marked`, `an_unselected_name_that_is_not_utf_8_next_to_a_manifest_changes_nothing`, `..._next_to_a_selected_file_changes_nothing`, `..._next_to_a_literal_input_changes_nothing`, `an_input_that_reaches_only_inside_a_submodule_gives_no_key`. (The coder says four of the `explain_hash` tests failed before; with the `codebase-vcs` test that is five.) None of the six covers B4's shape: that is why it was missed.
- Changed existing tests: none changed after their commit (the report says "None"; the diff of `95a5647..HEAD` on `tests/` is empty). No assertion weakened.
- Library rules: the added lines of `codebase-vcs/src` and `codebase/src` contain no `unwrap`, `expect`, `panic!`, `unsafe` or indexing (grep on the diff). The one `dedup_by` closure compares and ORs a bool.
- `touches`: every file the round changed (`codebase-vcs/src/files.rs`, `codebase-vcs/tests/files.rs`, `cache/gather.rs`, `cache/tree.rs`, `explain_hash.rs`, `docs/cache.md`, the run documents) is inside it. No decision or mission contract edited. `examples/` unchanged.
- API: `Tree` gained a defaulted method `submodule_under`; the in-memory tree of J5 keeps the default (`None`), so J5 does not exercise it (N15). Nothing public in `codebase-cache` changed.

## What depends on macOS or Windows

Unchanged from rounds 1 and 2: the UTF-8 tests are `cfg(unix)`, the submodule tests are not and run wherever CI runs them (they use `protocol.file.allow=always`); no job runs macOS or Windows while their matrix entries are commented out, so J4's cross-system equality and the `#[cfg(not(unix))]` code of `tree.rs` are checked by no job (N3).

## Notebook candidates (non-blocking)

New in round 3:

- N15. The J5 property test (2,000 generated repositories) runs on an in-memory tree whose `submodule_under` is the default `None`, and the generator has no submodule, so the submodule rules (a gitlink under a glob, under a literal prefix, under a dependency project) are checked only by a handful of fixed examples in `explain_hash.rs`. A generated submodule position would have found B4.
- N16. After a dedup, a flagged entry that collapsed a valid U+FFFD name and a non-UTF-8 name loses the valid file's mode and name: a conservative, documented loss (keyless only when selected). Keeping both entries, with the non-UTF-8 one dropped from `files` and listed in a separate set, would remove the collision altogether (see N14).

Left open from rounds 1 and 2 (unchanged):

- N1. The executable bit on Unix comes from the disk, on Windows from the index; they disagree with `core.fileMode=false`, NTFS or vfat mounts and `git update-index --chmod`, so two systems can give different keys for the same commit. Prefer the index mode for tracked files everywhere.
- N3. J4's cross-system equality is asserted by tests that no job runs while `macos-15` and `windows-2025` are commented out; the `#[cfg(not(unix))]` code of `tree.rs` is compiled by no job, and a symlink fixture on Windows is missing. Re-enable the matrix and run `explain_hash` and `codebase-vcs --test files` first.
- N6. `hashed_values` is a second loop beside `declared_values`, which `run` uses; K2 asked for the run's own function. A test that compares the two on the same scopes would pin them. `explain hash` also prints a key for a contract with `[env] mode = "loose"`, which `codebase run` refuses: MIS-0055 must not key a task the run does not run.
- N7. S7 (`record`) was written with its tests in one commit, no failing-first state; J5 lives in the binary and runs on an in-memory tree, so the disk reading is not in that property (see N15).
- N9. `design/11` says `codebase-cache` uses "`sha2` and `prost`"; it also uses `serde`, `serde_json`, `schemars`. `Mutation` and `preimage_with` are public test hooks in the shipped crate (`#[doc(hidden)]`); a `cfg(test)` or a feature would keep them out.
- N10. Tracked-but-missing files are dropped from the key without a warning (documented). A warning of the CBK-0602 family naming a selected path that git lists and the disk lacks would help a user who wonders why a deleted file changed a key.
- N12. DEC-0060 6 lists four keyless reasons; the dependency-project rule (a project the task depends on holds a submodule or a name that is not UTF-8) makes tasks keyless that select none of those paths, wider than "a selected file that cannot be read". It is safe and documented; the decision text could name it at its next revision (an owner call).
- N14. `list_files` returns a lossy `path` for a name that is not UTF-8, with a flag. Prefer returning raw bytes (an `OsString`) for the name and letting the caller decide, or at least `#[must_use]` on the flag. Any new reader of `list_files` (MIS-0055's store, `--affected`) must handle `non_utf8`.
- Submodule keyed by its gitlink commit id: a new component, so a new `key_schema` and an owner decision (DEC-0060). Until then a task that selects a submodule is keyless, the safe default.

Closed: N2, N4, N5, N8 (round 2), N11 (fix round 2, for the literal-prefix shapes; the wildcard-first shapes are B4), N13 (the tests commit of round 2 compiles).

## Rounds

Round 3 of 3. The mission is set `blocked` on B4 and the owner decides (a fix round 3 beyond the limit, or accepting the shape as a documented limit). Everything else in this round is verified: B1, B2 and B3 hold, the encoding, goldens and corpus are untouched, `plan` and `run` outputs equal main, and the full gate is green on `b8677f0`.
