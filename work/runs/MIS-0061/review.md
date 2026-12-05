# MIS-0061 review (reviewer)

Verdict: valid, with one open item that is not the code: K1's corpus dispatch (run 47520601871, on `d81a349`) had not finished when this review was written. Its result (`replay` and `report` green, no `blind`, `soak: week counted`) is the line K1 needs; the thread must read it before merging.

No blocking finding.

## CI

`ci` run 47521510355 on `77befed` (the head): `check (ubuntu-24.04)` success, with `scope`, `checks-report` and the fan jobs green. Earlier full run 47520631156 on `d81a349`: green.

## New tests

- `cargo test -p codebase --test cache_run`: 50 passed, 0 failed.
- `cargo test -p codebase-contract --test cache`: 4 passed, 0 failed.

## Milestones

| Id | Check read | Result |
| --- | --- | --- |
| K1 | `tests/corpus/mdx/overlay/codebase.toml`: `format` is a step of its own, `check` (build, test) `needs = ["format"]`, so the tests cannot write while prettier reads. Dispatch 47520601871 | overlay true; dispatch pending |
| K2 | `with_no_flag_and_no_configuration_the_cache_is_on`, `turned_off_nothing_changes_and_nothing_is_written`, `the_cache_flag_wins_over_a_machine_that_turned_it_off`, `summarize_with_the_cache_off_names_who_turned_it_off`; code in `run::cache_for` | true |
| K3 | `codebase-contract/tests/cache.rs` (false kept through a merge, true is CBK-0613 at its line, unknown key refused, schema has the table); `cache_run.rs` repository and layer tests; `validate.rs::cache` | true |
| K4 | docs and design lines in the diff (`docs/cache.md`, `corpus.md`, `run.md`, `ci.md`, `store.md`, `cli.md`, `design/01`, `06`, `12`), NB-0112 N2 | true |

## What I tried to break

A repository must never turn the cache on, and its `enabled = false` must beat `--cache`. In a scratch git repository outside the repo, with the built `codebase`, a `path:` layer and `codebase check`:

- layer `true`, repository silent: exit 2 (CBK-0411, "not a contract fragment: `cache.enabled = true`: a repository cannot turn the task cache on").
- layer `true`, repository `false` (an attempt to have the later layer hide it): still exit 2. The layer is validated alone, so `true` cannot be masked.
- layer `false`, repository `true`: exit 2, CBK-0613 at the value.
- layer `false`, repository silent: exit 0.

The `--cache` over `false` case is read in `cache_for`: the repository check comes first, before the flags. The tests `a_repository_turns_the_cache_off_even_against_the_flag` and `a_layer_turns_the_cache_off_for_the_repository` pass. Nothing broke. The only bypass is the hidden `--cache-home`, which `cache verify` uses on purpose and which only a user can type.

## Rules and process

No `unsafe`, `unwrap`, `expect`, `panic` or indexing in the library diff. No new dependency. No attribution line in the commits. Touched files are inside `touches`. No decision was edited. Changed existing tests are named in the report.

## Notebook candidates

- Commit `5512119` holds the K2 tests and the code together, so the "tests first" order cannot be seen from the history. Not a blocking rule of `AGENTS.md`.
- A layer's `enabled = true` is reported as CBK-0411 (the fragment is refused), not CBK-0613. Exit 2 is right, but the contract says "a new code (CBK-0613)" for `true` anywhere; the docs could say that a layer shows the 0411 wrapper.
- `codebase check --contract`, which reads one file, was not tried for a layer; not needed for the invariant.

Verdict: valid
