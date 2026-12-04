# MIS-0054 fix round 4

Merged origin/claude/optimistic-ptolemy-frzxhv first. Tests committed before code; each commit compiles. No new `key_schema`, no change to the key of any state without a submodule; goldens and corpus untouched.

## B5: the `/x` probe
- `select` in `cache/gather.rs` no longer probes `{path}/x`. New `excludes_all_of(ex, path)`: after stripping one trailing `/`, `ex` skips the reached gitlink only if it matches the gitlink path itself (or a directory above it), or, after removing one trailing `/**/*` or `/**`, the rest does. Anything else (an exclusion of some names under the submodule) skips nothing, so the task is keyless, CBK-0601.
- Tests (`explain_hash.rs`, submodule at `app/src/sm`, `app#build`, two commits with only the gitlink moving):
  - `an_exclusion_that_may_leave_something_under_the_submodule_does_not_skip_it`: keyless in both commits for `src/**/*.ts` with each of `!src/sm/x*`, `!src/sm/?`, `!**/x`, `!src/**/x`, `!src/*/x`, `!src/sm/*.js`, `!**/f.ts`, and `**/*.ts` with `!**/x`. Failed before the fix.
  - `an_exclusion_of_everything_under_the_submodule_skips_it`: keyed and stable in both commits for `src/**/*.ts` with each of `!src/sm`, `!src/sm/`, `!./src/sm`, `!/app/src/sm`, `!/app/src/sm/**`, `!src/sm/**`, `!src/sm/**/*`, `!src/s*`, `!src/s?`, `!**/sm`, `!src/**`. All stay keyed.
- `docs/cache.md` states the exact exclusion rule. Still five `- CBK-06xx:` lines.

## Tests changed after their commit
None.

## Gate (Linux, own CARGO_TARGET_DIR, CARGO_PROFILE_DEV_DEBUG=0, after the last edit)
fmt, clippy `-D warnings`, `cargo nextest run --workspace --locked` (1721 passed, 11 skipped), `cargo xtask shop --check`, `cargo deny check`, `cargo xtask lint-selftest`, `codebase check` (0 errors, 0 warnings, 1 info): all clean. gitleaks not run. No em dash.
