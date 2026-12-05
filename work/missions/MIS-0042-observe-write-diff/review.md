# MIS-0042: review (light lane)

Reviewed: the merge `1f7a10c` against its first parent (12 mission commits, `4665fcb`..`f91deae`), plus the report commit `8f7bd97`.

## Verdict: not valid, one blocker

- **B1** (AGENTS.md rule: "a test fixed after its commit is named in the report"). Two test files were changed after their test commit, and `report.md` does not name them. It names only `9e0a76b`.
  - `crates/codebase-observe/tests/observe.rs:445`, changed in `ac47a7e` (feat J1). The runtime `assert!(ENTRY_BYTES <= 96)` became `const { assert!(ENTRY_BYTES <= 96) }`. That is stronger, not weaker.
  - `crates/codebase/tests/observe_cli.rs:208`, changed in `7a039a2` (feat J2). The "not a git work tree" fixture went from `core.bare=true` to a `GIT_WORK_TREE` that points to a missing directory. The assertions are unchanged. I checked that a directory with no `.git` exits 4 (CBK-0203) before observe starts, both with and without `--observe`, so the substitute is reasonable.
  - Fix: name both in `report.md`. No code change is needed.

No other finding makes a milestone line false. The code is sound, and the two attacks below found nothing.

## CI (cited, not re-run)

- `ci` run 47091386681 on `8f7bd97` (the reviewed merge plus the report): `scope` full (base `70782a2`), `gate` green, Linux `check` green. Results in that job:
  - fmt and clippy clean.
  - `cargo nextest run --workspace --locked`: 1,290 run, 1,290 passed, 10 skipped.
  - The new step "Observe on a large repository" passed (`a_large_repository_stays_within_the_bounds`, 3.58 s).
- macOS and Windows: not run. Their `check` jobs are commented out in `ci.yml:161-162` by owner decision, so "on the three systems" (J1 to J3) and "CI green on the three systems" (J4) are unproven there. This is not a coder finding; the orchestrator's merge rule has to handle it.
- `tools-real` run 47091386814 on `8f7bd97` failed. The cause was `node_real`, which got no byte from nodejs.org within 120 s (`idle_timeout`). It is unrelated to this mission, and `tools-real` was green on the next head (`43677bf`, run 47092180398).
- `observe` workflow: newer pushes to the branch cancelled it on `8f7bd97`, `43677bf` and `79081dc` (runs 47091386897, 47092180425, 47092856888). It succeeded on `8c93dbc`, run **47093571225**, artefact `observe-report` (id 15712062487):
  - `report.json` validates against `schema/codebase-observe-1.json`: status `complete`, 1 task `.#check` observed, 0 writes, 2,064 entries, peak RSS 29.8 MiB.
  - `summary.txt` reads `ok .#check 1 attempt 118.4s`.

## Commands run here (Linux, `CARGO_TARGET_DIR` in the scratchpad)

| Command | Result |
| --- | --- |
| `cargo nextest run -p codebase-observe -p codebase-vcs --test observe --test listing` | 20 passed (17 + 3) |
| `cargo nextest run -p codebase --test observe_cli --test observe_links --test observe_workflow` | 19 passed |
| `cargo nextest run -p codebase --test observe_size --run-ignored only` | 1 passed (10.5 s, debug) |
| `cargo nextest run -p codebase --test observe_size` | 2 passed (`a_lowered_hard_limit_gives_too_large`) |
| `codebase check` | exit 0 |
| `codebase check --strict --delegates` | exit 4 here, only because `gitleaks` is not installed; `gate` is green in CI |
| `git ls-remote` for `actions/checkout` v4.2.2 and `actions/upload-artifact` v4.6.2 | both match the pinned SHAs (`11bd7190…`, `ea165f8d…`) |

## Milestones

| Id | Covering check | Status |
| --- | --- | --- |
| J1 | `codebase-observe/tests/observe.rs`. Each change kind: `each_change_is_found`. Same-size rewrite: `a_same_size_rewrite_right_after_the_snapshot_is_modified`. FIFO: `a_fifo_is_recorded_and_never_opened`. Link and decoy: `a_link_out_of_the_tree_is_one_entry_…`, which counts `looked_at`. `under_link`: `a_directory_replaced_by_a_link_…`. Outputs: `outputs_rooted_relative_negated_last_match_wins_and_directories`. Unreadable pattern: `an_unreadable_pattern_hides_nothing_and_is_named`. `the_hard_limits_give_too_large`. `a_snapshot_accounts_at_most_96_bytes_…`. `the_same_input_gives_byte_identical_reports`. | met on Linux; macOS and Windows not run |
| J2 | `observe_cli`: (a) `a_write_into_src_…`, `a_failed_task_…` with goldens; (b) `writes_into_the_outputs_and_ignored_…`; (d) `the_exit_codes_and_the_summary_…` (0, 1, 2, 4), `an_interrupted_run_exits_130_…`, `not_a_git_work_tree_…`, `a_report_that_cannot_be_written_…`; (e) `usage_errors_start_nothing`; (f) `the_report_validates_and_equals_its_golden` (jsonschema in `observe_fixture::report`), `the_schema_file_is_the_generated_one`. `observe_links` covers (c). (g) is the CI full suite. | met on Linux; macOS and Windows not run |
| J3 | `observe_size::a_large_repository_stays_within_the_bounds` (time, RSS, ignored files, SIGINT within 2 s) and `a_lowered_hard_limit_gives_too_large`; new step in `ci.yml:275-278` | met on Linux; macOS and Windows not run |
| J4 | `observe_workflow.rs` (5 tests), S1 in the Log, `codebase check` exit 0, the docs, the CI run above, observe run 47093571225 | met, except "CI green on the three systems". The observe run id is not in `report.md` yet (N3). |

Every touched file is inside `touches`. `crates/codebase-run/` was not changed. No decision was edited, and the mission file got only its status and Log. No third-party dependency was added; the internal crate is in `deny.toml` and the selftest. `examples/` was not touched, and the diff contains no secret. Every test commit precedes its code commit (J1 `301a1b2` → `ac47a7e`, J2 `6c81b21` → `7a039a2`, J3 `0d1ab47`, J4 `30fdb23` → `d776e03`).

## What I tried to break

1. **No link is followed, no FIFO is opened.** I ran the debug `codebase run --observe` under `strace -ff` on a scratch repository (in the scratchpad, outside the repo). The task:
   - made an untracked FIFO;
   - replaced the tracked `src/` by a symlink to an outside directory that holds `a.rs`, 50 decoys and a FIFO;
   - added a symlink to the outside FIFO;
   - appended to a tracked file.

   What happened:
   - The report was `type changed src` (link), `removed src/a.rs` and `src/b.rs` (`under_link`), `created fifo_link` (link) and `modified keep/x`.
   - Every call by the codebase process was `statx(AT_SYMLINK_NOFOLLOW)` or `readlink`, with no `openat` or stat of any outside path or of anything under `src` once it was a link.
   - A second run replaced a tracked file by a FIFO. It was reported `type changed` and was stat'd only, never opened.

   Nothing broke.
2. **Never a gate.** A task that exits 3 after moving `.git` away gave exit 1, the same as without `--observe`. The output was one `codebase: observe: cannot list …` line, the report said `unavailable`, and the next task was skipped as without observe. A directory with no `.git` gave exit 4 with and without `--observe`. Nothing broke.

## Notebook candidates

- **N1.** An untracked FIFO, socket or device created by a task is not reported at all, because `git ls-files --others` lists only regular files and links. `docs/observe.md` (Limits, around line 78) does not say so. J1's FIFO check covers only a listed path.
- **N2.** J2(c)'s `stats.entries < 20` (`observe_links.rs:71`, `:128`) cannot catch observe following a link, because git never lists beneath a symlink. Only J1's `looked_at` count guards that invariant. Under step 3 of the prompt, a check that cannot fail is a finding.
- **N3.** `report.md` (condensed) leaves out the `git ls-remote` SHA check of the pinned actions (the contract asks for it; I verified both) and the observe run id that J4 asks for (47093571225 on `8c93dbc`).
- **N4.** `observe.yml` builds `cargo-nextest` and `cargo-deny` from source on every run, while `ci.yml:200-211` caches them. With `cancel-in-progress` on pull requests, three of the four PR runs were cancelled by newer pushes before finishing.
- **N5.** When the job is cancelled, the upload step uploads `summary.txt` alone (138 bytes). `if-no-files-found: error` does not fire while one file exists, so an artefact without `report.json` can exist.
- **N6.** In the text report, `type changed` is 12 characters and breaks the 10-column alignment of the other change kinds (`type changed packages/a/src` next to `created   …`). This is cosmetic; the goldens fix it as it is.
- **N7.** The `codebase-fetch` test `deep_paths_stay_within_the_bound_of_the_path_table` missed its 60 s time bound once under load (S1 Log). It is a possible flake, outside this mission.
- **N8.** Two J4 commits (`30fdb23`, `d776e03`) lack the `MIS-0042 J4,` prefix in their messages; the report already notes this.
