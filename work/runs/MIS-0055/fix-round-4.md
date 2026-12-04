# MIS-0055 fix round 4 (coder)

Merged `origin/claude/optimistic-ptolemy-frzxhv` first. Tests committed before the code (`3728c5b`, then `e3b8a1d`).

## B8: a project directory with glob characters

`refusal` (the one place that judges a pattern, N27) first refuses a task whose project directory has, in any component, `*`, `?`, `[`, `]`, `{`, `}`, `\`, or a leading `!`, `^` or `@`: `uncacheable`, reason "the directory of the project has glob characters in its name"; nothing is walked, deleted or restored. The literal part of a rooted pattern is free of them by construction: a first component with `*` or `?` is refused as a wildcard start, and `{`, `}`, `[`, `]`, `\` make the pattern unreadable.

## N25: one normalisation

`codebase_observe::Outputs::resolve(project_dir, pattern)` is public and returns the repository-relative pattern and whether it is a `!` pattern, or `None` when unreadable. The matcher's `readable` is that function; the cache's `resolved` calls it. The second copy of the list of unreadable characters is gone.

## N22 docs, N26 reason

`docs/cache.md` no longer says "so that a hit never deletes files it does not own" (the message of the refusal lost it too: "outputs must start with a literal directory: `<pattern>`"). It says that a wildcard in a later component (`/packages/*/dist/**`, `/packages/**/*.js`) deletes every untracked or ignored file it matches in every directory the wildcard names, outside `node_modules`, on a miss and every hit, that outputs should name one build directory, and the rule for project names.

## Tests (crates/codebase/tests/cache_run.rs)

- `a_project_whose_name_has_glob_characters_is_never_cached_and_its_siblings_are_safe`: projects `x*a`, `x?a`, `*`, `[x]xa`, `x{x,y}a`, each with sibling `packages/xxa/dist` ignored files as sentinels; two runs; exact reason; 0 records.
- `a_literal_start_through_node_modules_keeps_what_it_does_not_name` (`/packages/a/node_modules/.cache/**`, user file `node_modules/other/k.txt`, stale `.cache/old.txt`; miss, hit, hit).
- `a_pattern_that_names_node_modules_walks_it` (`/packages/a/node_modules/**`: a start that is `node_modules` itself is walked, cleaned, captured, restored). The exception to the skip only matters for a start that is `node_modules`, so the reviewer's row alone cannot catch an unconditional skip; this one does.
- `a_pattern_with_dot_dot_is_walked_where_it_resolves` (`x/../dist/**`).
- N26: the wildcard-start test asserts the exact reason per row.

Mutations, each reverted (`cache_run`, 44 tests): the `node_modules` skip made unconditional fails `a_pattern_that_names_node_modules_walks_it`; the walk starts unresolved (project dir plus the pattern as written) fails 4 tests (`..`, node_modules x2, the store test); the glob-name check removed fails the B8 test. All pass unmutated.

## Gate

fmt, clippy `-D warnings`, full nextest after the last edit (1817 passed, 11 skipped), `codebase` and `codebase-cache` nextest 3 more times (785 passed), `codebase check` (0 errors, 0 warnings), `cargo xtask lint-selftest`, `cargo xtask shop --check`, gitleaks (no leaks). No unwrap, expect, panic, indexing or str slice added in library code; no dependency. Not pushed.
