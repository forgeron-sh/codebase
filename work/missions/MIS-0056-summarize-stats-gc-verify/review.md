# MIS-0056 review, round 1 (reviewer, full lane)

Reviewed sha: `b478ee3` (tests `10ed1e9`, `8b4a5ca`, `2b8b9ca`, `26bd71f`; code `91dadec`, `0c22a31`, `1dd7662`, `05bc615`, `ef0c182`; report `b478ee3`). Base for the old-code replay: `7fbfa9b` (MIS-0055 done). Attacks were run with `target/debug/codebase` of the reviewed sha on real git repositories created under `/home/claude/attack*`, outside the repository.

## Verdict: VALID

No blocking finding. One non-blocking finding is worth fixing soon (N1: `verify` can write into the working tree through an absolute link); the rest are notebook candidates.

## Commands

- CI: run [47423047526](https://github.com/forgeron-sh/codebase/actions/runs/47423047526) on `b478ee3`, full (not reduced). Job `check (ubuntu-24.04)` green: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (1898 run, 1898 passed, 11 skipped), `codebase check`, `codebase check --strict --delegates` with gitleaks. `checks-report` and the fan and per-project check jobs green. Not re-run here.
- New tests by name, run by me: `cargo test -p codebase --test cache_summarize` (8 passed), `--test cache_gc` (10), `--test cache_stats` (8), `--test cache_verify` (11); `cargo test -p codebase-cache --test gc` (13), `--test stats` (11), `--test verify` (7), `--test why` (12). 80 passed, 0 failed. Run as root: the permission cases skip, as in the coder's runs.
- Concurrency tests, 5 times in a row (`gc::two_hundred_collections_started_during_a_restore_never_remove_what_it_reads`, `gc::a_collection_killed_after_any_step_leaves_no_record_naming_a_missing_blob`, `cache_gc::a_collection_started_while_a_run_restores_...`, `cache_verify::a_collection_is_not_kept_waiting_by_a_verify_...`): all green each time; wall time per round 18.2 s, 17.8 s, 17.3 s, 13.3 s, 11.9 s.
- `codebase check --strict --delegates` with gitleaks 8.28.0 on PATH: 0 errors, 0 warnings, 16 rules. `gitleaks git --log-opts=7fbfa9b..HEAD`: no leaks.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | `cache_summarize::a_change_of_each_kind_of_component_is_named_in_the_line_and_equals_its_golden` (13 kinds against `tests/expect/cache/summarize.txt`), `a_first_run_says_no_earlier_record_and_a_hit_says_nothing`, `summarize_without_the_cache_is_a_usage_error`, `the_json_holds_the_miss_with_or_without_summarize`, `a_last_entry_or_a_preimage_that_cannot_be_read_is_no_earlier_record`; canary: `why::a_hashed_value_is_never_in_the_sentence_only_its_digest` and the golden's HASHV line | yes, with N2 (toolchain and matrix only in `why.rs`) |
| J2 | `codebase-cache --test gc` (LRU, shared blobs, `--max 0`, corrupt records, links, 200 rounds during a held restore, a collection killed after each step) and `codebase --test cache_gc` (CLI, releases untouched, automatic collection with and without the lock held) | yes, with N3 |
| J3 | `cache_stats::a_second_worktree_hits_what_the_first_stored_and_stats_says_so_per_worktree` (schema validation, golden `tests/expect/cache/stats.txt` masked), `a_counter_file_that_cannot_be_read_is_counted_and_skipped` | yes |
| J4 | `cache_verify::a_task_that_writes_the_time_is_not_reproducible_and_fix_removes_only_its_record`, `a_deterministic_task_is_reproducible_and_nothing_changes` (tree digest before and after), `the_copy_is_removed_on_ctrl_c_and_on_termination_and_the_task_is_stopped` | yes for the fixture; N1 shows a case outside it |
| J5 | `docs/cache.md` (summarize, stats, gc, verify, eviction, CBK-0610 to 0612 each once), `docs/cli.md`, `docs/run.md`; V5 numbers in the Log, `docs/cache.md` and NB-0106; full gate green in CI | yes; hashing is 90 % and 94 % of a warm run, far over the 10 % budget, and the stat cache is proposed (not built) as the contract asks |

## New checks against the old code (`7fbfa9b`, own target dir)

The `codebase-cache` test files (`gc`, `stats`, `verify`, `why`) and `cache_verify` do not compile there (the API is new). Of the CLI tests: `cache_summarize` 7 of 8 fail, `cache_gc` 8 of 10 fail, `cache_stats` 6 of 8 fail. Those that pass on the old code: the three `fixture_tool` helpers, `cache_gc::a_hit_updates_the_use_time_of_its_record` (MIS-0055 already set the time, as the contract allowed) and `cache_stats::a_bad_format_is_a_usage_error` (clap rejects the unknown subcommand anyway). Neither proves anything about this mission (N5).

## What I tried to break

1. **gc against concurrent restores, from outside.** A repository of 20 projects, each task writing a 400 kB output; 65 rounds of `codebase run build --cache --jobs 4` with `codebase cache gc --max 0` started at a random delay (0 to 0.3 s) during the run. Result: 0 failed runs, 0 wrong outputs (every `out/big.bin` compared with its source), 60 hits interleaved with collections. gc waits for the shared lock the run holds; a hit is never left half restored.
2. **verify writes into the working tree through a link (N1).** Repository with `packages/a/side` an absolute link to `<repo>/shared` (committed), and a task `mkdir -p out && echo fixed > out/made.txt && date +%s%N >> side/side.txt`. `run --cache`, then `cache verify`: exit 0, "reproducible", and `shared/side.txt` in the user's working tree gained a line. The copy keeps the link as an absolute link, so the re-run writes into the original.
3. `cache stats` against oversized and odd counter files: reading is bounded (`MAX_FILE` 64 KiB, `symlink_metadata` before read, saturating sums); by reading only.

## Process

- Tests committed before the code for J1 to J4 (each `test(cache)` commit precedes its `feat(cache)`). The report names the tests changed after their commit (cache_gc assertions, stats golden placeholder, indexing replaced by `get`/`pointer`); I read them: setup and access changes, no assertion weakened that I could find.
- No decision edited. The mission file changed in `status` and the Log only; MIS-0057 changed in `needs_owner` and the Log (the owner's answer, orchestrator's). No dependency added (`Cargo.toml` and `Cargo.lock` unchanged; `ctrlc` was already there). `examples/` unchanged.
- Every touched file is inside `touches` but `crates/codebase/src/explain.rs` (N4).

## Findings

None blocking.

## Notebook candidates

- **N1. `cache verify` can write into the working tree through an absolute link** (`crates/codebase/src/cache/verify.rs:404-406`, `copy_tree`). A link whose target is absolute and inside the repository is copied as is, so a re-run writes through it into the user's tree; `docs/cache.md:159` and `:167` say the working tree is only read. A task writing by absolute path does the same and cannot be stopped without a sandbox (INI-0008), but the link case is fixable: rewrite an absolute target inside the root to the same path inside the copy, or make the task uncacheable for verify and say so. At least the document should name the limit. Test: attack 2 above, with the digest of the tree before and after.
- **N2. J1 toolchain identity and matrix value are not in the CLI golden** (`crates/codebase/tests/cache_summarize.rs:152`, `tests/expect/cache/summarize.txt`); only `why::the_toolchain_the_platform_the_command_and_a_matrix_value_are_named` covers them, from hand-made components. A matrix value is reachable end to end with a workflow step and two matrix values; the toolchain needs two tool versions in the fixture.
- **N3. The automatic collection runs only when the run stored something** (`crates/codebase/src/run/cache.rs:441`), while V3 says "when the store is over its limit". A store left over a lowered `[cache] max_size` by runs that only hit is never collected until a miss is stored. Reasonable, declared in the report; `docs/cache.md` should say it.
- **N4. `crates/codebase/src/explain.rs` is outside `touches`** (`task_keys`, read-only, additive, for `verify`).
- **N5. Two new checks pass on the old code**: `cache_stats::a_bad_format_is_a_usage_error` and `cache_gc::a_hit_updates_the_use_time_of_its_record`.
- **N6. Hashing is 90 % to 94 % of a warm run** (V5); the stat cache of NB-0106 is a decision the owner has to take before MIS-0057's soak reads timings.
