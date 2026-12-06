# MIS-0061 report (coder)

Branch `claude/project-thread-v86cn1`, PR 65. Contract by the thread, lint of `work/prompts/contract.md` passed.

## What was built

- K1: the mdx overlay (`tests/corpus/mdx/overlay/codebase.toml`) runs `format` in a step of its own, before the step that runs `build` and `test`. Cause of NB-0112 N2, read from the dispatch logs and the repository at `cdc3247`: the package tests write unformatted files into the tree (`packages/esbuild/test/esbuild.js`, `packages/mdx/test/context/fixture-<random>.js`, `packages/loader/test/webpack.cjs`) and delete them, so `prettier --check` running beside them exited differently from one run to the next, and `.#format` was excluded as unstable and blind.
- K2: `cache_for` (`crates/codebase/src/run/mod.rs`) now treats "no flag, no configuration" as on. Order: the repository's `[cache] enabled = false` wins (even over `--cache`; the internal `--cache-home` of `cache verify` is excepted), then `--no-cache` / `--cache`, then the machine's `[cache] enabled`. A home that cannot be found leaves the cache off and says so once, instead of failing. The line said when on lost "experimental" and says how to turn it off. `--summarize` with the cache off names who turned it off.
- K3: the contract gains `[cache] enabled` (`CacheSettings`); `true` is CBK-0613 (located at the value); `schema/codebase-1.json` regenerated.
- K4: `docs/cache.md` ("Turning it off", CBK-0613), `docs/corpus.md` (no week count, what a weekly run means), `docs/run.md`, `docs/cli.md`, `docs/ci.md`, `docs/store.md`, `design/01`, `design/06`, `design/12`.

## Milestones to checks

| Id | Check |
| --- | --- |
| K1 | `corpus.yml` dispatch on the branch (see the Log of the mission for the run and its soak line) |
| K2 | `cache_run.rs`: `with_no_flag_and_no_configuration_the_cache_is_on`, `turned_off_nothing_changes_and_nothing_is_written`, `the_cache_flag_wins_over_a_machine_that_turned_it_off`, `summarize_with_the_cache_off_names_who_turned_it_off` |
| K3 | `crates/codebase-contract/tests/cache.rs`; `cache_run.rs`: `a_repository_turns_the_cache_off_even_against_the_flag`, `a_layer_turns_the_cache_off_for_the_repository`, `a_repository_that_turns_the_cache_on_is_a_contract_error`; `json_schema` |
| K4 | the docs above |

## Decided where the contract left room

- The repository's off wins over `--cache`, and says why once only when `--cache` was given (otherwise the run stays silent, as with `--no-cache`).
- `--cache-home` (hidden, used by `cache verify` to re-run against an empty store) ignores the repository's off, so `verify` still works in a repository that turned the cache off.
- The line for a missing home is printed only when no flag decided; a flag `--cache` with no home is still the environment error it was.

## Existing tests changed after their commit

Their goldens are those of a run without the cache, so they now say it: `run_cli.rs` (two tests) and `run_json.rs` pass `--no-cache`; `cache_summarize.rs::summarize_without_the_cache_is_a_usage_error` turns the cache off in the machine configuration; `cache_run.rs` `without_the_cache_nothing_changes...` is renamed `turned_off_...` and its reference run is `--no-cache`. Nothing they check is weakened.

## Not done

Nothing outside the contract. The workspace tests were not run in full locally (DEC-0065): the whole `-p codebase` suite was run once before the last fixes, and the three targets that failed were fixed and re-run; the gate is the CI.
