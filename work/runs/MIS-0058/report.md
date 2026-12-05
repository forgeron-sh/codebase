# MIS-0058 report (coder)

Branch `claude/project-thread-dao92l`, from `40adf0c`. Pull request [#63](https://github.com/forgeron-sh/codebase/pull/63). No spike.

## What I built

**C1, `cache verify` (NB-0107 N1, N3).** `crates/codebase/src/cache/verify.rs`: the copy of the working tree now rewrites the target of a link that is absolute and inside the working tree to the same path inside the copy. The test is `strip_prefix` of the canonical root. If that fails, the longest existing ancestor of the target is canonicalized, so a target written through another spelling of the root (`/var` for `/private/var`) is rewritten too. Every other target is copied as written. Once the copy is complete, every link of the copy is resolved the way the kernel resolves it: links are followed one after another, a `..` goes up from where a link led, parts that do not exist are taken as written, and more than 40 links counts as a loop. If any link lands outside the copy, the task is not re-run. It is reported as `not re-run` with CBK-0612 (the existing code: "could not re-run a task"), and the message names the link, its target and "outside the repository". This covers absolute targets outside the root and relative targets that climb out. The check is done after the copy and before the run, so nothing is followed. `docs/cache.md` describes the links in the copy, CBK-0612's new case and the limit, and says that the automatic collection runs only after a run that stored something (N3).

**C2, the soak count (NB-0109 N1, N4).** `xtask/src/corpus/`:

- Each commit now carries `excluded`: the output paths left out, with task and source.
- Each commit carries `blind`: the tasks nothing of which was compared. A task is blind when every output path it has in either run is excluded, or when its exit status is excluded (unstable at `start`) and so is every path.
- Each commit carries `result`: `clean`, `finding`, `blind` or `non_reproducible_late`.
- At the last replayed commit, when it is not `start`, the harness runs one more uncached run after the first one and compares the two. A difference outside what is already excluded becomes a `NonReproducible` with source `late` and its `commit`. It is reported, not excluded.
- `totals` gains `blind` and `non_reproducible_late`. The report gains `soak` (`counts`, `reasons`). The text ends with `soak: week counted` or `soak: week not counted: <reasons>`.
- The exit code is unchanged: 0 unless there is a finding or an error.

Every new field is optional, so the change is a compatible change of `codebase-corpus/1`. A test strips the new fields from a fresh report and validates it against the committed schema. The NB-0108 N1 correction is a bullet of the MIS-0058 update in NB-0109.

**C3, the job (NB-0109 N5, N8, N9).** `.github/workflows/corpus.yml` now has two jobs:

- **`replay`** writes the report to `$RUNNER_TEMP/corpus-out/` (outside the checkout). A step that runs whatever the replay's result (`if: always()`) seals it with `sha256sum` and puts the digest in the job output `sha256`. The report is handed on as `corpus-report-unchecked`, kept one day.
- **`report`** (`needs: replay`) runs only when a seal exists. It builds only `-p xtask` and checks that the seal is 64 hex digits, then that the report matches it (`sha256sum --check --strict`, with the seal passed through `env`, never interpolated). It reads the report with the new `xtask corpus --check-report`, which parses it into the harness's own `deny_unknown_fields` types, checks `schema`, and prints the text plus the soak line. It then writes the text to the step summary, sets the output `counts=true|false`, emits a `::warning title=soak::` when the week does not count, and uploads `corpus-report` for 90 days.

Both jobs have `permissions: contents: read`, a checkout with `persist-credentials: false`, pinned actions, and no secret or token. `download-artifact` is pinned at the commit `release.yml` already uses.

The checker in `xtask/tests/corpus_workflow.rs` now:

- refuses a block scalar as the value of `uses`/`permissions`;
- refuses a workflow keyword spelled with another case. A fixed list of the keys this syntax uses is compared lowercased; `env` names are not in it.
- checks each job for `runs-on`, `timeout-minutes`, its own `permissions:` and a credential-free checkout;
- checks the layout: exactly `replay` then `report`, the report written under `$RUNNER_TEMP`, the seal output, no `corpus-report` upload in `replay`, the `needs`/seal/schema/keep/`counts=` lines in `report`, and nothing of the corpus in `report`.

## Milestones and their checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | verify never writes outside its copy | `cache_verify::an_absolute_link_inside_the_repository_points_into_the_copy_and_the_tree_is_unchanged` (link `packages/a/side -> <repo>/shared`, task appends to `side/side.txt`; tree digest of the whole root, links and modes, unchanged; `shared/side.txt` unchanged), `cache_verify::a_link_that_leaves_the_repository_makes_the_task_not_verifiable_and_it_is_not_re_run` (absolute and relative escaping links: `not re-run`, CBK-0612, link named, the outside file not appended to); unit tests `cache::verify::tests::*` (resolution like the kernel, rewriting through another spelling of the root, the copy's links). Both CLI tests fail on the code before (run on `1d8d4aa`, the tests commit: the first because `shared/side.txt` gained a line, the second because the task was re-run and called reproducible) |
| J2 | a blind week is not clean | `cargo test -p xtask --test corpus`: `a_task_whose_only_output_is_declared_non_reproducible_is_blind_and_the_week_does_not_count` (fixture `blind`, 3 commits, the last a hit), `an_output_that_differs_at_the_last_commit_only_is_non_reproducible_late` (fixture `late`), `a_report_without_the_new_fields_still_validates`, `check_report_reads_a_report_and_refuses_one_the_schema_does_not_allow`; the honest, undeclared and narrow tests gained soak assertions; every report validates against `tests/corpus/codebase-corpus-1.json`. On the code before (`2a4ad51`): 5 of 7 fail |
| J3 | the job | `cargo test -p xtask --test corpus_workflow` (21 tests): `the_report_is_sealed_by_the_replay_job_and_kept_by_a_job_that_replays_nothing`, `a_layout_where_the_corpus_could_rewrite_its_report_fails`, `the_report_job_is_held_to_the_same_rules`, `a_block_scalar_as_the_value_of_uses_or_permissions_fails` and `a_key_spelled_with_another_case_fails` (the old checker, at `e97b3be`, returns no problem for either: "found []"), `the_committed_workflow_passes`. Dispatch run on this branch: see below |
| J4 | documented | `docs/cache.md`, `docs/corpus.md`; NB-0107 N1 N3 and NB-0109 N1 N4 N5 N8 N9 marked fixed, with an update paragraph; `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` clean locally; workspace tests from the CI `check` job |

## Where the mission left room

- **CBK code.** I reused CBK-0612 (not re-run) instead of adding a code. That code lives in `codebase-cache`, outside `touches`, and its meaning ("could not re-run, nothing said of the record") fits.
- **Scope of the refusal.** Any link of the working tree that leaves it makes every task unverifiable, not only the tasks that could reach the link. The copy is the whole tree, and a task can reach any part of it. A repository with an absolute link to a system path (a `.venv`) loses `verify` until the link is made relative. This is said in Limits.
- **Blind and exit status.** A task whose exit status was measured unstable and that has no compared output is blind too. Otherwise a flaky test task would make the week blind on that test without saying so.
- **Late differences are reported, not excluded.** A false hit on that path at the last commit is still a finding.
- **The schema check of the report job** is a parse into the harness's types with `deny_unknown_fields`, not a JSON Schema validator. No dependency was added, and `the_committed_schema_is_the_generated_one` keeps the committed schema equal to those types.
- **Layout argument (C3).** This is the layout the contract names. The residual risk is written in `docs/corpus.md` Limits: a process of the corpus that outlives its task, as the same user, could rewrite both the report and the seal before the seal step ends. GitHub ends such processes only at the end of the job. Running the replay as another Unix user, then `pkill -u` that user before sealing, would close it. That needs `sudo` on the runner and makes the toolchains readable to that user; I did not build it because I could not test it outside the weekly job. **Corrected in fix round 1 (review B2):** this understated the risk. The corpus ran as the runner's user, so any of its code could append to the runner's file-command files and take over every later step of `replay`, the seal included, without outliving anything. The replay now runs as a user `corpus` with no sudo; see `fix-round-1.md` and `docs/corpus.md`.
- **The soak signal** is three things: the summary line `soak: week counted|not counted: ...`, the `report` job output `counts`, and a `soak` warning annotation. The annotation is the easiest of the three to read through the REST API (check-run annotations).

## Outside `touches`

- `tests/corpus/codebase-corpus-1.json` was regenerated (`cargo xtask corpus --schema`). C2 requires the change ("added compatibly ... the report validates against its schema"), and `the_committed_schema_is_the_generated_one` fails without it. The file is not in `touches`. The diff is additions only.
- `work/missions/MIS-0058-*.md`: status and Log only.

## Tests changed after their commit

- `xtask/tests/corpus_workflow.rs`: the helper `job_bodies`, added in the tests commit `e97b3be`, moved into the checker part of the file in `c72beca`. Its body is unchanged; no assertion changed.
- `xtask/tests/corpus.rs`: `check_report_reads_a_report_and_refuses_one_the_schema_does_not_allow` was written with the code of J3 (`c72beca`), not before it.
- `crates/codebase/src/cache/verify.rs`: the existing unit test `the_copy_leaves_the_skipped_paths_out_and_keeps_links_as_links` changed with the code (new `copy_tree` signature). It gained assertions on the rewritten absolute link and on `leaving_link`; none was removed.
- The `Rig` of `cache_verify.rs` gained a task `side`, in the tests commit.

## What I could not do

- `cargo test --workspace` was not run locally (as the launch says); the CI `check` job runs it. Locally, `xtask --test j2` fails because `cargo-deny` is not installed here; it runs in `nightly.yml`.
- No local corpus replay. The dispatch of `corpus.yml` on this branch (below) is the run of the real corpus with the new layout and rules. If it shows a repository blind at every commit, that is the mission's Stop-when.

## Runs

- CI `ci` run [47509833929](https://github.com/forgeron-sh/codebase/actions/runs/47509833929) on `4117692` (the last code commit): `check (ubuntu-24.04)` green, "1971 tests run: 1971 passed, 11 skipped", fmt, clippy, `codebase check` and `codebase check --strict --delegates`.
- `corpus.yml` dispatched on this branch (`c72beca`, the workflow and harness of this mission): run [47509663604](https://github.com/forgeron-sh/codebase/actions/runs/47509663604), green. `replay` succeeded. `report` printed `corpus.json: OK` for the seal, then `corpus: 15 repositories, 90 commits, 0 false hits, 0 missed affected, 0 errors, 176 hits, 302 misses` and `soak: week counted`. Artifacts: `corpus-report` (90 days) and `corpus-report-unchecked` (1 day). No repository was blind and none was late non-reproducible, so the Stop-when on blind weeks is not met. One commit had outputs that differed without a hit (not a finding), as before. The run on `main` after merge is still the orchestrator's, as J3 says.

## What the reviewer should attack first

1. `leaving_link` and `in_copy` in `verify.rs`: a link chain, a `..` after a link, a link through a directory link, a link to the store or to the scratch directory, a dangling absolute link inside the root that a task writes through.
2. The trust argument of C3. It holds only if nothing but the seal step can write the seal (see Limits).
3. Whether the case rule and the block-scalar rule of the checker refuse something legitimate.
