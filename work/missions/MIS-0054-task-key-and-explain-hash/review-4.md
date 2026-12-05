# MIS-0054 review, round 4 (full lane, an extra round authorized by the owner's delegate after three rounds)

Reviewer: fresh session, never the coder, never the reviewer of rounds 1 to 3. Reviewed sha: `1bd7d93` (head of `claude/optimistic-ptolemy-frzxhv`; fix round 3 commits `5fc4c7b` tests, `ec3985d` code, `1bd7d93` report). Previous review: `review-3.md` (sha `b8677f0`). Date: 2026-12-04. Nothing was pushed.

## Verdict: not valid

B4 is fixed for every wildcard shape I could build: `**`, `*`, `?`, leading `/`, `./`, `../`, several inputs, negations in either order, nested submodules, a submodule at the project root, in a dependency project. B1, B2, B3 and N11 hold. The keys of valid states, the goldens and the corpus are untouched, `plan` and `run` cannot be affected, and the full gate is green.

One blocking finding remains, in the exclusion half of the new rule: a `!` entry that excludes only part of a submodule is read as excluding the whole gitlink, so the task keeps a key while files its inputs select inside the submodule are not read (B5). It is a false hit, the class that DEC-0060 6 forbids, and it is the "negation" side of the rule you asked me to attack. The fix is two lines and a test.

## Command results (my own, `CARGO_TARGET_DIR=/tmp/claude-0/r4target` outside the repository, `CARGO_PROFILE_DEV_DEBUG=0`, cleaned at the end)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | ok |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | ok |
| `cargo nextest run --workspace --locked --no-fail-fast` | 1719 run, 1719 passed, 11 skipped, 130.8 s (matches the coder's count) |
| `cargo xtask shop --check` | ok (exit 0) |
| `codebase check` (this repository) | conform, 0 errors, 0 warnings, 1 info, 16 rules |
| `cargo deny check` | exit 0 (the same two `unused-wrapper` warnings as before, not new) |
| `cargo xtask lint-selftest` | passed |
| `key_vs_affected` (J5, 2,000 generated repositories) 5 times in a row | 4 tests, 4 passed each time: 12.1 s, 12.4 s, 11.4 s, 11.5 s, 12.2 s (the first wall time, 35.9 s, includes a rebuild) |

gitleaks is not installed in this session, so `codebase check --strict --delegates` was not run. No em dash in the diff of the round or in this review.

## B4, attacked from my own repos

Method: `repo-basic` copied into a fresh git repository (`GIT_CONFIG_GLOBAL=/dev/null`, `core.autocrlf=false`), `build` rewritten to a single `inputs = [...]` line, a real submodule added with `git submodule add` from a second local repository with two commits, `explain hash app#build` (`app#build` needs `^build`, so `core` and `lib` stay keyed), the gitlink moved between the two commits and the key read again. "keyless" is CBK-0601 naming the right path, identical in both commits. "keyed" is a 64-hex key, identical in both commits.

Must be keyless (submodule at `app/src/sm` unless said):

| Inputs | Result |
| --- | --- |
| `src/**/*.ts`, `**/*.ts`, `**`, `src/*/*.txt`, `src/s*`, `src/s?/f.ts`, `src/?m/**`, `src/*`, `src/*.ts` | keyless |
| `/app/src/**/*.ts`, `/app/**/*.ts`, `./src/**/*.ts`, `../app/src/**/*.ts`, `/**/*.ts`, `/**` | keyless |
| `!src/other/**` before or after `src/**/*.ts`; `!src/**/*.test.ts`; two inputs `scripts/*.sh`, `src/**/*.ts` | keyless |
| literal `src/sm/f.ts`, `src/sm`, `src`, `src/sm*/**`, `/app/src/sm/f.ts` | keyless |
| `src/[s]m/f.txt`, `src/{sm,x}/f.txt` | keyless by CBK-0600 (the matcher refuses brackets and braces), not by the submodule rule |
| submodule at `app/sm` with `**/*.ts` or `*.ts`; at `app/src/a/b/sm` with `src/**/*.ts`, `src/*.ts`, `src/**`; at `app/docs/sm` with `**/*.ts`; at `vendor/sm` with `/**/*.ts` | keyless |
| submodule at `lib/src/sm` or `core/src/sm` (a dependency of `app`), any of `src/**/*.ts` or `src/util.ts` | `app#build` CBK-0601 "a file of the project lib, which app#build depends on"; `lib#build` itself CBK-0601 "a submodule is selected: lib/src/sm" |
| `src/**/*.ts` plus `!src/sm/*.js`, `!**/f.ts` (partial exclusions that do not exclude the gitlink) | keyless |
| `src/sm/f.ts` plus `!src/sm/f.ts`; `src/sm/**` plus `!src/sm/**` | `src/sm/f.ts` keyless (the exclusion does not reach the gitlink path), `src/sm/**` keyed (the whole contents excluded: correct) |

Must stay keyed and stable (identical key before and after the gitlink moves):

| Inputs | Result |
| --- | --- |
| literal `src/util.ts` next to a submodule at `app/src/sm` | keyed |
| submodule at `app/docs/sm`, `app/sm` or `vendor/sm` with `src/**/*.ts`, `src/**`, `src/*/*.txt` | keyed |
| submodule at `core/src/sm` or `other/src/sm`, target `other#build` / `app#build` (no dependency on `core`) | keyed |
| `src/**/*.ts` plus `!src/sm`, `!src/sm/`, `!./src/sm`, `!/app/src/sm`, `!/app/src/sm/**`, `!src/sm/**`, `!src/sm/**/*`, `!src/s*`, `!src/s?`, `!src/s?/**`, `!**/sm`, `!**/*`, `!src/**` | keyed (a real exclusion of the gitlink; the order of the `!` entry does not matter) |

Over-conservative, safe: `*.ts` with a submodule at `app/sm`, `src/*.ts` with a submodule at `app/src/a/b/sm`, a single `*` in the last segment (it cannot descend); `/**/*.ts` makes every project's task keyless when any gitlink exists in the repository (correct, since `**` reaches all). See N17.

Global, manifest and lockfile inputs are literal paths (`self.global`, `project.manifests`), not globs, so the glob rule does not apply to them; a gitlink named as one gives `Stat::Submodule` (read in `project_files` and `named`). Not attackable with a wildcard.

## Blocking finding

### B5. A partial exclusion is treated as excluding the whole submodule (false hit)

`crates/codebase/src/cache/gather.rs`, `select`: a reached gitlink is skipped when

```
input_reaches(ex, path) || input_reaches(ex, &format!("{path}/x"))
```

The first half is right (an exclusion that reaches the gitlink path reaches everything under it, because `input_reaches` appends `/**`). The second half is a probe with an invented file named `x`, and it says "excluded" for any exclusion that happens to match a file called `x` under the gitlink, although it excludes almost nothing in it.

Repro (the same setup as B4, submodule at `app/src/sm` holding `f.ts` and `f.txt`, two commits, only the gitlink moves):

```
inputs = ["src/**/*.ts", "!src/sm/x*"]   keyed, key a3424199... in both commits
inputs = ["src/**/*.ts", "!src/sm/?"]    keyed, key a3424199... in both commits
inputs = ["src/**/*.ts", "!**/x"]        keyed, key a3424199... in both commits
inputs = ["src/**/*.ts", "!src/**/x"]    keyed, key a3424199... in both commits
inputs = ["src/**/*.ts", "!src/*/x"]     keyed, key a3424199... in both commits
inputs = ["**/*.ts",     "!**/x"]        keyed, key a3424199... in both commits
```

`app/src/sm/f.ts` matches `src/**/*.ts` and none of those exclusions, so it is selected, it is not listed or read, and its content cannot move the key: the B2 false hit again, now through the exclusion. `!src/sm/*.js` and `!**/f.ts` are handled right (keyless), which shows the probe is the only fault. The shapes are unusual (an exclusion of a file name that is also a plausible glob match for `x`), but the rule says "a `!` exclusion of the gitlink skips it", and these exclusions do not exclude the gitlink. The test `an_input_that_cannot_reach_the_submodule_keeps_its_key` covers only `!src/sm`, so the probe went unnoticed.

Minimal fix: drop the `/x` probe and test the exclusion against the gitlink path alone, plus the exclusion with a trailing `/**` removed (so that `!src/sm/**` still excludes the gitlink; I did not check whether `input_reaches` alone matches `sm/**` against `sm`, the probe may be there for that, so the tests below must show `!src/sm/**`, `!/app/src/sm/**` and `!src/sm/**/*` keep their key). Tests first, on `app#build` with a submodule at `app/src/sm`: `src/**/*.ts` plus each of `!src/sm/x*`, `!src/sm/?`, `!**/x`, `!src/*/x` gives no key in both commits; `!src/sm/**`, `!src/sm`, `!src/s*` stay keyed. No new `key_schema`, no change to the key of a state without a submodule.

## B1, B2, B3, N11 re-run (built binary, real git repositories)

| Attempt | Result |
| --- | --- |
| B3: untracked `app/docs/q\xff`, `app/package.json\xff` (manifest neighbour), `shared/config.json\xff` (literal input neighbour), a valid name `app/docs/x\u{FFFD}` | the five keys of the untouched repository, all SAME |
| B1: selected `app/src/u\xff.ts` | `app#build` and `app#test` CBK-0601 naming `app/src/u\u{FFFD}.ts`; the other projects keep their keys |
| B1: `lib/src/i\xff.ts` (a project `app` depends on) | `lib#build` CBK-0601, `app#build` CBK-0603 (needs `lib#build`), `app#test` CBK-0603; others keep their keys |
| B2 and N11: `src/**`, `src/sm/**`, `src/sm`, `src/sm*/**`, `/app/src/sm/f.ts`, a submodule at `lib/src/sm` | keyless as in round 3, in both commits |
| `src/[s]m/f.txt`, `src/{sm,x}/f.txt` | CBK-0600 (matcher cannot read it), not a key |

## Other checks of the round

- Keys of valid states did not change. `git diff b8677f0..HEAD` touches only `crates/codebase/src/cache/gather.rs`, `cache/tree.rs`, `tests/explain_hash.rs`, `docs/cache.md` and the run documents: nothing in `tests/` (goldens, corpus, `tests/expect/cache/repo-*.json`), `schema/` or `crates/codebase-cache/`. They pass byte for byte in my full nextest run. A repository with no gitlink gets `Vec::new()` from `submodules_reached`, so no key of it can move.
- `plan` and `run` byte identical to main: `crate::cache` is used only by `explain.rs` (grep), and the round touches nothing outside `cache/`, so the 194-invocation comparison of round 3 still stands; I did not rebuild main.
- Tests before code: `5fc4c7b` (tests) comes before `ec3985d` (code); `5fc4c7b` is the old code plus the two new tests. On it (`git archive` to a scratch directory outside the repository, own `CARGO_TARGET_DIR`): `a_wildcard_above_a_submodule_gives_no_key_in_both_commits` FAILS, as it should; `an_input_that_cannot_reach_the_submodule_keeps_its_key` passes on the old code, which is expected (it guards over-reach, and the old code reached too little), so it proves nothing about the fix but does guard the new rule.
- Changed existing tests: none. The test diff is 73 added lines in one file, no existing line touched.
- Library rules: the added lines of `gather.rs` and `tree.rs` contain no `unwrap`, `expect`, `panic!`, `unsafe` or indexing (grep on the diff). `submodules_reached` sorts and `find`s; no `[i]`.
- `touches`: every file of the round is inside it. No decision or mission contract edited. `examples/` unchanged.
- API: `Tree::submodule_under` became `submodules_reached(prefix, wildcard)`, crate-private (`pub(crate)`), defaulted to none. Nothing public changed.
- `docs/cache.md`: the submodule bullet states the rule, still five `- CBK-06xx:` lines. It says "a `!` entry that excludes the gitlink ... change nothing", which B5 contradicts for the shapes above until fixed.

## What depends on macOS or Windows

Unchanged: the submodule tests are not `cfg(unix)` and run wherever CI runs them; no job runs macOS or Windows while their matrix entries are commented out (N3).

## Notebook candidates (non-blocking)

New in round 4:

- N17. The wildcard rule is conservative in two ways: a single `*` or `?` in the last segment (`src/*.ts`, `*.ts`) cannot descend yet reaches every gitlink below the directory; and `/**/*.ts` (rooted `**`) makes every task keyless when the repository holds any gitlink. Counting the wildcard segments after the literal start (a gitlink deeper than the number of `*` segments with no `**` cannot be reached) would remove the first. Safe as it is.
- N18. The exclusion test of `select` runs once per glob per gitlink and builds a `format!` each time; negligible, but a precomputed set of excluded gitlinks would read better after B5 is fixed.

Left open from earlier rounds (still open, unchanged):

- N1. The executable bit on Unix comes from the disk, on Windows from the index; they disagree with `core.fileMode=false`, NTFS or vfat mounts and `git update-index --chmod`. Prefer the index mode for tracked files everywhere.
- N3. J4's cross-system equality is asserted by tests that no job runs while `macos-15` and `windows-2025` are commented out; the `#[cfg(not(unix))]` code of `tree.rs` is compiled by no job.
- N6. `hashed_values` is a second loop beside `declared_values`, which `run` uses; `explain hash` also prints a key for a contract with `[env] mode = "loose"`, which `codebase run` refuses (MIS-0055 must not key a task the run does not run).
- N7. S7 (`record`) was written with its tests in one commit; J5 runs on an in-memory tree, so the disk reading is not in that property.
- N9. `design/11` says `codebase-cache` uses "`sha2` and `prost`" and also uses `serde`, `serde_json`, `schemars`; `Mutation` and `preimage_with` are public `#[doc(hidden)]` test hooks in the shipped crate.
- N10. Tracked-but-missing files are dropped from the key without a warning (documented); a CBK-0602 family warning would help.
- N12. DEC-0060 6 lists four keyless reasons; the dependency-project rule is wider than "a selected file that cannot be read". Safe and documented; the decision text could name it (an owner call).
- N14. `list_files` returns a lossy `path` with a `non_utf8` flag; prefer raw bytes for the name. Any new reader of `list_files` (MIS-0055's store, `--affected`) must handle the flag.
- N15. J5 runs on an in-memory tree whose `submodules_reached` is the default (empty) and its generator has no submodule, so the submodule rules (reach, exclusion, dependency project) are checked only by fixed examples. A generated submodule position and a keyless oracle would have found B4 and B5. Fix round 3 declined it (not cheap).
- N16. After a dedup, a flagged entry that collapsed a valid U+FFFD name and a non-UTF-8 name loses the valid file's mode and name: conservative, documented.
- Submodule keyed by its gitlink commit id: a new component, so a new `key_schema` and an owner decision (DEC-0060). Until then a task that selects a submodule is keyless, the safe default.

Closed: N2, N4, N5, N8, N11, N13. B4 is closed for every shape that does not involve a partial exclusion (see B5).

## Rounds

Round 4, an extra round beyond the three of `work/FLOW.md`, authorized by the owner's delegate. B1, B2, B3, B4 and N11 hold; one blocking finding (B5) remains, with its fix and its tests written above. If the owner wants a further fix round, it is a two-line change in `select` and one test; the alternative is to accept the shape as a documented limit, which is the owner's call, not the reviewer's.
