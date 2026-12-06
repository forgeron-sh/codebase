# MIS-0054 fix round 3

Merged origin/claude/optimistic-ptolemy-frzxhv first. Tests committed before code (tests commit, then the fix). Each commit compiles. No new `key_schema`, no change to the key of any state without a submodule: goldens, corpus and `tests/expect/cache/repo-*.json` untouched and passing.

## B4: a wildcard above a submodule
- Rule (conservative, as told): for every non-excluded input glob, a gitlink is reached when the glob's literal start is the gitlink or goes through it (round 2), or when the glob has a wildcard and the gitlink is below the directory the literal start is in (`app/src/` for `src/**/*.ts`, `app/` for `**/*.ts`). A gitlink that a `!` entry of the same task excludes is skipped. A reached gitlink makes the task keyless with CBK-0601 and the same reason ("a submodule is selected: <path>; ...").
- Code: `Tree::submodule_under` became `Tree::submodules_reached(prefix, wildcard)` (defaulted to none); `DiskTree` implements it; `select` in `cache/gather.rs` filters the result by the exclusions.
- A glob with no wildcard (a literal path) only counts the through-check, so `src/util.ts` next to a submodule at `src/sm` keeps its key.
- Dependency-project rule: unchanged (a submodule anywhere in a project the task depends on is already keyless; it uses no prefix logic).
- Tests (`explain_hash.rs`, real submodule at `app/src/sm`, `app#build` with the inputs replaced): `a_wildcard_above_a_submodule_gives_no_key_in_both_commits` for `src/**/*.ts`, `**/*.ts`, `src/**/f.txt`, `**/f.txt`, `src/s?/f.txt`, `src/*/*.txt` (CBK-0601 with the path, before and after the gitlink moves; failed before the fix); `an_input_that_cannot_reach_the_submodule_keeps_its_key` (submodule at `app/docs/sm` with `src/**` and with `src/**/*.ts`; literal `src/util.ts`; `src/**/*.ts` with `!src/sm`): same key before and after the commit moves.
- `docs/cache.md`: the submodule bullet states the rule and the two non-effects. Still five `- CBK-06xx:` lines.

## N15
Not done, left for the notebook: the J5 oracle models keys by file bytes and would need a keyless model for gitlinks (its own matcher, the reach rule, the exclusions), which is not cheap. The rule is covered by the fixed examples above on a real git repository.

## Tests changed after their commit
None.

## Gate (Linux, own CARGO_TARGET_DIR, CARGO_PROFILE_DEV_DEBUG=0, after the last edit)
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (1719 passed, 11 skipped), `cargo xtask shop --check`, `cargo deny check`, `cargo xtask lint-selftest`, `codebase check` (0 errors, 0 warnings, 1 info): all clean. gitleaks not run. No em dash.
