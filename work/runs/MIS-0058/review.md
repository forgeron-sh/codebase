# MIS-0058 review, round 1 (reviewer, full lane)

Code reviewed at `8c06e9f` (head `77570e3` only adds orchestrator bookkeeping in `work/`), against `main` `c2b3e08`.

## Verdict: not valid

Two blocking findings:

- **B1. `cache verify` breaks an absolute link to an existing file written through another spelling of the root, then calls the task not reproducible.** `crates/codebase/src/cache/verify.rs:455-458`: when `strip_prefix(root)` fails and the target itself exists, `part == target`, `rest` is empty, and `copy.join(inside).join("")` adds a trailing `/`. A file link `packages/a/log.txt -> /alias/logs/new.txt` (with `/alias -> <root>`) becomes `<copy>/logs/new.txt/` in the copy. Opening it fails with ENOTDIR, so the re-run exits 2. `verify` then prints `NOT REPRODUCIBLE ... CBK-0611`, exits 1, and `--fix` removed the record (reproduced with the real binary, below). This makes C1's first line false ("points, in the copy, at the same path inside the copy"), and it is the exact case the coder added this branch for (`/var` and `/private/var` on macOS). The unit test `an_absolute_target_through_another_spelling_of_the_root_points_into_the_copy` only covers a missing target (`alias/shared/new`) and a directory, so it cannot see this. Fix: join `rest` only when it is not empty, and add a test for an existing file through the alias.
- **B2. The C3 residual risk is understated in `docs/corpus.md:130` (and in `:109`, and in the report's "Layout argument", `report.md:50`).** The docs name only "a process of the corpus that outlives its task". But any code of the corpus can reach the seal step without outliving anything: the runner's file-command files (`$RUNNER_TEMP/_runner_file_commands/set_env_*`, `add_path_*`) are written by the same user, and the replay works inside `$RUNNER_TEMP/corpus`. A line `LD_PRELOAD=...` or `BASH_ENV=...` appended there, or a `PATH` entry with a fake `sha256sum`, runs in the `Seal the report` step and in `upload-artifact`, so the seal can be made over a forged report. I checked that Codebase's strict environment strips `GITHUB_ENV` from a task (fixture `envinj`: the task saw `unset`). The route by the file's path does not need the variable; I reasoned it from the runner's documented layout and did not run it on a runner. As built (it is the contract's own layout), C3's property, "the third-party code cannot reach it before upload", does not hold, and the docs present it as nearly held. At the least the Limits must say that the corpus can reach every later step of `replay`, the seal included, and that the seal only proves nothing changed between the jobs. Whether to separate the replay (another Unix user, or a container with no access to `$RUNNER_TEMP`) is the owner's call, since the contract names this layout. The mission should be set `blocked` on that question (AGENTS.md: a wrong contract is not edited during the mission).

## Commands and CI

- CI `ci` run [47509833929](https://github.com/forgeron-sh/codebase/actions/runs/47509833929) on `4117692` (the last code commit): `check (ubuntu-24.04)` (job 145642502554) green, "1971 tests run: 1971 passed, 11 skipped". Head run 47513577716 on `77570e3` is reduced: its `scope` job says "B 4117692..., run 47509833929: success, every check job success; verdict reduced". The run on `8c06e9f`, 47513530774, is reduced in the same way.
- Corpus dispatch on the branch: run [47509663604](https://github.com/forgeron-sh/codebase/actions/runs/47509663604) at `c72beca`, `replay` and `report` green. The `report` log shows `corpus.json: OK`, `corpus: 15 repositories, 90 commits, 0 false hits, 0 missed affected, 0 errors, 176 hits, 302 misses` and `soak: week counted`. The run on `main` after merge (J3) is still the orchestrator's.
- At `8c06e9f`, run myself: `cargo test -p codebase --test cache_verify` 13 passed; `--bin codebase cache::verify` 3 passed; `-p xtask --test corpus` 8 passed; `--test corpus_workflow` 21 passed.
- Five runs in a row: `corpus` 12, 3, 2, 2, 3 s (the first includes the build); `cache_verify` 14, 4, 5, 4, 5 s. All green.
- The new checks on the code before the change, each worktree under `/tmp` with its own `CARGO_TARGET_DIR`:
  - `1d8d4aa`: both new `cache_verify` tests fail (11 passed, 2 failed).
  - `2a4ad51`: 5 of 7 `corpus` tests fail (the blind, late and compatible-report tests, plus the honest and undeclared tests with their new soak assertions).
  - `e97b3be`: 5 `corpus_workflow` tests fail (both bypasses and the three layout tests).
  - The new unit tests of `verify.rs` need the new code to compile.

## Milestones

| Id | Check that covers it | Status |
| --- | --- | --- |
| J1 | `cache_verify::an_absolute_link_inside_the_repository_points_into_the_copy_and_the_tree_is_unchanged`, `..._a_link_that_leaves_the_repository_makes_the_task_not_verifiable_...`, unit tests `cache::verify::tests::*`. Both CLI tests fail at `1d8d4aa`. | true for the invariant "never writes outside its copy". C1 line 1 is false for an aliased file link (B1). |
| J2 | `corpus::a_task_whose_only_output_is_declared_non_reproducible_is_blind_...`, `an_output_that_differs_at_the_last_commit_only_is_non_reproducible_late`, `a_report_without_the_new_fields_still_validates`; schema validation in every test | true |
| J3 | `corpus_workflow` (21 tests), both bypasses failing on the old checker. The `main` dispatch is pending (orchestrator). | true as line checks. The property of C3 is not met (B2). |
| J4 | `docs/cache.md`, `docs/corpus.md`; NB-0107 N1 N3 and NB-0109 N1 N4 N5 N8 N9 marked fixed; CI gate green | false while `docs/corpus.md:130` understates C3 (B2) |

## Process

- Tests came before code: `1d8d4aa`, then `d593964`; `2a4ad51`, then `437d961`; `e97b3be`, then `c72beca`. Each tests commit compiled and ran in the pre-fix runs above.
- No assertion was weakened. The removed lines of `corpus_workflow.rs` are the global `runs-on` and `timeout-minutes` checks, which moved into the per-job checks of `layout_problems` (stricter). In `cache_verify.rs`, the `Rig` gained the task `side` (setup only). The later test changes are named in the report.
- Touches: all inside, except `tests/corpus/codebase-corpus-1.json`. Its diff is +132/-0. The new `required` lists are inside the new definitions only (`Excluded`, `Soak`), and `Source` gains `late`, so the change only adds. The mission file changes are status and Log only. `MIS-0059` comes from the orchestrator's `40adf0c`.
- No decision edited, no dependency added, `examples/` untouched, no secret in the diff.

## What I tried to break

### C1: real binary, real git repositories

Scripts in `/tmp`. For each case: a tree digest of repository, home and outside directory (paths, types, modes, link targets, file hashes), taken before and after `cache verify`.

| Case | Result |
| --- | --- |
| Link chain, relative then absolute inside the root | reproducible, digest unchanged |
| Link chain, absolute then absolute | reproducible, digest unchanged |
| `..` after a link, `side -> <root>/shared/sub/../../../outside` | not re-run, CBK-0612, digest unchanged |
| Directory link then `..`, `side -> d/../..` with `d -> <root>/shared/sub` | reproducible, writes went into the copy, digest unchanged |
| Dangling absolute file link inside the root | reproducible, digest unchanged |
| Dangling link through an alias of the root | not run with the binary; the unit test covers it (missing target) |
| **Existing file link through an alias of the root** | **`NOT REPRODUCIBLE`, CBK-0611, exit 1; `--fix` "removed the record of packages/a#side" (B1)** |
| Link to `/` | not re-run, CBK-0612 |
| Link to the repository root itself | reproducible, digest unchanged |
| File link (not a directory link) | reproducible, digest unchanged |
| Link to the store (home inside the repository) | reproducible, digest unchanged |
| Link to the scratch directory (`TMPDIR` inside the repository) | reproducible, digest unchanged |

No copy was left in `TMPDIR` in any case.

Links the task makes during the re-run:

- A task that runs `git checkout -- side` in the copy restores the committed absolute target and writes through it. The working tree's digest changed (`shared/side.txt` gained a line). The docs cover this only as "a task that writes to an absolute path by itself"; see the notebook.
- A task `git diff --exit-code` fails in the copy, because the rewritten link differs from the index. Result: a false CBK-0611 (notebook).
- In a linked worktree (`.git` is a file holding an absolute `gitdir:`), a task that runs `git status` rewrote the user's `.git/worktrees/<name>/index` (its hash changed). Codebase itself did not write it: without git in the task, the index was unchanged. This contradicts "`.git` ... only read" (`docs/cache.md:167`). It existed before this mission and is outside C1's links (notebook).

CBK-0612 is reused and documented (`docs/cache.md`, the codes section). "Any leaving link makes every task unverifiable" is stated in Limits.

### C2: real harness, real git fixtures under `/tmp`

- The excluded pattern `dist/*.js` covers every output only from the second commit on (the first commit also writes `dist/a.map`): commit 1 is `clean`, commits 2 and 3 are `blind`, and the result is `soak: week not counted`. Correct.
- Exit status unstable at `start`, no output: every commit `blind`, the week not counted. Correct.
- Exit status unstable, with an output that is compared: `week counted`. This is by design, since the output is compared.
- The `late` fixture: covered by the tests and green 5 times.

I found no way to get `week counted` with a blind task under the contract's definition. Two gaps remain outside it (notebook): a task in one run only (`tasks_differ`, `mod.rs:1165`) is neither blind nor a reason, and `--check-report` trusts a `soak` already in the report instead of computing it again (`mod.rs:160`).

### C3: `corpus_workflow` checker, run from a scratch crate on 14 edited copies of `corpus.yml`

- Refused:
  - `uses:` with its value on the next line;
  - `uses :`;
  - a flow `permissions` with `actions: write`.
- Accepted, all weakening the report job:
  - `sha256sum --check --strict || true`;
  - `continue-on-error: true` on the check step;
  - `if: false` on the check step;
  - `counts=true` in both branches;
  - the report job running `xtask corpus --only x` (a replay in `report`, although `docs/corpus.md:109` says the file is checked for "nothing of the corpus in `report`");
  - `--package codebase`;
  - keeping a file other than the checked one;
  - dropping the seal condition of `report`.
- Refused although legitimate: the env variables `PATH:` and `NAME:` ("spelled with another case"). The comment at `corpus_workflow.rs:195` says env names are not among the keywords, but `path` and `name` are (`:210`, `:232`).

None of these makes a milestone line false: these are line checks, and review guards meaning.

## Notebook candidates

- `verify`: a task that recreates a link from git (`git checkout`) writes through the committed absolute target into the working tree; the docs should say so.
- `verify`: the rewritten link makes `git diff --exit-code` tasks look not reproducible (CBK-0611, and `--fix` removes a good record).
- `verify` in a linked worktree: git in a task writes the user's `.git/worktrees/<n>/index` through the absolute `gitdir:`; `docs/cache.md:167` says `.git` is only read.
- `corpus --check-report` trusts the report's `soak` and should compute it again from the commits.
- `tasks_differ` (a task in one run only) is not a soak reason.
- The `corpus_workflow` case rule refuses env names `PATH`/`NAME`/`ID`/`RUN`...; restrict it to keys outside `env:`.
- The `corpus_workflow` layout check accepts `|| true`, `continue-on-error`, `if: false`, an unconditional `counts=true` and `xtask corpus` without `--report` in `report`; `docs/corpus.md:109` overstates what it checks.
