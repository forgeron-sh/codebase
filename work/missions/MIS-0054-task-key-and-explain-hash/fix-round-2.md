# MIS-0054 fix round 2

Merged origin/claude/optimistic-ptolemy-frzxhv first. Tests committed before code (`95a5647`, then the fix). Each commit compiles. No new `key_schema`, no change to the encoding or to the key of any valid state: goldens and corpus untouched.

## B3: the flag leaked to the previous entry
- `crates/codebase-vcs/src/files.rs`: the dedup closure now ORs `non_utf8` only when the two lossy paths are equal, then drops the later entry. A valid name no longer inherits the flag of the entry sorted after it.
- Same bug class elsewhere: searched every use of `ListedFile`, `non_utf8` and lossy path comparisons in `codebase-vcs` and `codebase`. The only other consumer is `DiskTree::open`, which copies the flag of each entry to a set keyed by its own path; it merges nothing. One remaining, intended conservatism: a valid name that contains a literal U+FFFD and a non-UTF-8 name with the same lossy text share one path, and both are treated as non-UTF-8 (keyless only if selected).
- Tests: `codebase-vcs/tests/files.rs` `a_valid_name_before_one_that_is_not_utf_8_is_not_marked` (`a/package.json` next to `a/package.json\xff`, untracked and staged). `explain_hash.rs`: an unselected non-UTF-8 name next to a manifest (`app/package.json\xff`), next to a selected file (`app/srd\xff`) and next to a literal input (`shared/config.json\xff`); the report with it, untracked or staged, equals the report without it. All four failed before the fix.

## N11: an input inside a submodule
- `Tree` has a new defaulted method `submodule_under(prefix)`; `DiskTree` answers when the literal start of a glob is a gitlink path or goes through one. `select` then returns the same CBK-0601 submodule reason ("a submodule is selected: <path>; schema 1 does not read the commit of a submodule"), instead of only the CBK-0602 warning. The in-memory tree of the J5 test keeps the default.
- Test `an_input_that_reaches_only_inside_a_submodule_gives_no_key` (inputs `src/sm/**` and `src/sm/lib.txt` with a submodule at `app/src/sm`): failed before. The existing test that a submodule selected by nothing leaves keys unchanged still passes.
- `docs/cache.md`: the submodule bullet and the CBK-0601 line say it, plus one sentence that an unselected non-UTF-8 name changes no key. Still exactly five `- CBK-06xx:` lines.

## Tests changed after their commit
None.

## Gate (Linux, own CARGO_TARGET_DIR, CARGO_PROFILE_DEV_DEBUG=0, after the last edit)
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (1717 passed, 11 skipped), `cargo xtask shop --check`, `cargo deny check`, `cargo xtask lint-selftest`, `codebase check` (0 errors, 0 warnings, 1 info): all clean. gitleaks not run. No em dash.

The non-UTF-8 tests are `cfg(unix)`; the submodule tests run everywhere git does.
