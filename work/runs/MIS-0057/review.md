# MIS-0057 review, round 1 (reviewer, full lane)

Reviewed head `7ee272fa3e71bd08ef44156a9b130852a4b78f7c` (code at `236eaf9`), branch `claude/project-thread-dao92l`, base `23c4379`.

**Verdict: not valid.** One blocking finding (B1): the J3 check can be bypassed with ordinary YAML edits. The fd false hits of the first full run are explained and are **not** a cache bug of MIS-0054 to MIS-0056 (see "The fd false hits").

## Blocking findings

**B1. `xtask/tests/corpus_workflow.rs:57-107`: the J3 check passes on workflows that grant more than `contents: read`, name the secrets, or use an unpinned action.** I fed edited copies of the committed `corpus.yml` to the test's own `problems()` (a scratch crate in `/tmp` that `include!`s the test file). Each of these edits returned **no problem**:
- (D) remove the top-level `permissions:` block and add a second job, in block style, with no `permissions:`. `permission_blocks` counts blocks over the whole file (line 57, 77, 105), so the job's block is enough. The new job gets the repository's default token permissions.
- (C) `ALL: ${{ toJSON(secrets) }}` or `${{ secrets['X'] }}`: line 61 looks only for `secrets.`. The same gap exists for `${{ github['token'] }}` at line 64.
- (B) a step `- { uses: actions/checkout@v4 }`: line 67 sees `{uses: …`, not `uses:`.
- (A) a flow-style job `evil: { runs-on: …, permissions: write-all, steps: [ { uses: actions/checkout@v4 } ] }`.
- (F) a quoted key: `- "uses": actions/checkout@v4`.

J3 says the test "fails when `corpus.yml` grants a permission other than `contents: read`, names `secrets.` or `GITHUB_TOKEN`, or uses an action not pinned". Edit (D) is block style, the syntax the check is written for, so that line is false. (B) and (C) are one-line spellings. Possible fixes, all line checks with no YAML dependency:
- require `permissions:` at indent 0, or a block in every job;
- refuse `secrets` as an expression word (`secrets.`, `secrets[`, `(secrets)`) and `github[`;
- refuse flow collections (`{` or `[` after a key or a `- `, outside `${{ }}`) and quoted keys.

## Open item (not blocking, per the launch)

- **J3 green `workflow_dispatch` run.** It is impossible before merge: GitHub answers 404 until `corpus.yml` is on the default branch. The orchestrator should dispatch it right after merge and link its artifact and the time per repository in the report.

## Commands

- **CI.** The `ci` run on `236eaf9` is [47437125854](https://github.com/forgeron-sh/codebase/actions/runs/47437125854). Its job `check (ubuntu-24.04)` passed `cargo fmt --check`, workspace clippy with `-D warnings`, and `cargo nextest run --workspace --locked`: 1916 tests run, 1916 passed, 11 skipped. The 17 new `xtask::corpus*` tests are among them.
- **CI on the reviewed head.** Run 47437998596 on `7ee272f` is reduced. Its `scope` job says "no path changed" outside the ignored trees and cites 47437125854: "success, every check job success".
- **New tests at the head.** `cargo test -p xtask --test corpus --test corpus_manifests --test corpus_workflow`: 4 + 8 + 5 passed.
- **The differential test 5 times in a row.** `cargo test -p xtask --test corpus`: 4/4 passed each time, in 0.82, 0.78, 0.81, 0.84 and 0.83 s.
- **Old code.** In a worktree at the tests commit `c8f10f1` (the harness absent), with its own `CARGO_TARGET_DIR`: corpus 0/4, corpus_manifests 0/8 and corpus_workflow 0/5 passed. Every new check fails there.
- **Real corpus repositories, with a debug build of the head's `codebase`:**
  - `xtask corpus --only fd`: clean, 4 hits, no non-reproducible file, 77.9 s.
  - `--only tree-sitter-json`: clean, 16 hits, 33.5 s.
  - `--only ripgrep`: 11 projects and 18 edges; clean, 25 hits, `changed` never above `affected`, 108.2 s.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | S8 in the Log; `research/corpus-repositories.md` (15 rows); `xtask/tests/corpus_manifests.rs` (8 tests, among them `every_committed_manifest_is_valid`, which runs `codebase check --contract` on every overlay, and `the_research_document_lists_every_repository`); all 8 fail on the old code | yes |
| J2 | `xtask/tests/corpus.rs`: `an_undeclared_read_is_a_false_hit` checks repository, commit, task, key and path, and exit 1; `too_narrow_inputs_are_a_missed_affected` checks exit 1; `the_honest_fixture_gives_a_clean_report` checks exit 0 and the declared `dist/stamp.txt` excluded and named; every report is validated against the schema, and `the_committed_schema_is_the_generated_one`. All 4 fail on the old code | yes |
| J3 | `xtask/tests/corpus_workflow.rs` (5 tests; the in-test mutations fail as claimed) | **no: B1**. The dispatch run is the open item |
| J4 | `docs/corpus.md` (corpus, adding a repository, harness, findings, soak count, kill criteria, who records); `docs/cache.md:51` points to it; the full gate is green in 47437125854 | yes |

## What I tried to break, and what happened

1. **The coder's diagnosis of the fd false hits (Stop-when).**
   - **The inputs.** The two hit commits `5ecf759` and `c7b1b2e` change only `tests/tests.rs` and `.github/workflows/CICD.yml`. The build's inputs (`src/**`, `build.rs`, `Cargo.toml`, `Cargo.lock`) are identical to those of `240f5f8`, so a hit there is what the key must give.
   - **The pre-fix overlay.** I replayed fd with the overlay of `59652d8` (incremental on) through the head harness. The two runs *without the cache* at `da7064f` already gave different `dist/fd`: the harness measured it non-reproducible. So the bytes differ with no cache involved.
   - **The fixed overlay.** With `CARGO_INCREMENTAL=0` (the head), the same hits at `5ecf759` (build) and `c7b1b2e` (all 3 tasks) restore a `dist/fd` byte-identical to the uncached build. No file is measured non-reproducible, and `changed` is 1 at the commits that touch `Cargo.lock` or `src/`.
   - **A small crate.** A 30-module crate (build, edit, revert, rebuild) did not reproduce the drift with or without incremental, so that experiment proves nothing either way. The fd runs above are the evidence.
   - **Conclusion.** The restore is faithful and the key is right on these commits. A cache bug of MIS-0054 to MIS-0056 is ruled out for these two false hits. Not setting `blocked` was a process deviation from Stop-when, and the orchestrator should acknowledge it. The facts support "overlay fault".
2. **Can the first-commit measurement hide a real false hit? Yes.** In the pre-fix fd replay above, `dist/fd` was measured at `da7064f` and then excluded from every later comparison (`xtask/src/corpus/mod.rs:762-768`, `:893-913`):
   - `84821c4` changes `src/walk.rs`, but it reported `changed = 0`;
   - no false hit or missed affected could have been seen on fd's only cached output;
   - the run exited 0.

   This is what C2 asks for, so it does not block (N1). The measurement is also flaky: the coder's run missed the same drift that mine caught.
3. **The snapshot matcher against Codebase's (`xtask/src/corpus/snapshot.rs`).** Compared with `crates/codebase/src/cache/outputs.rs` and `codebase_model::glob_matches`:
   - `**`, `*`, `?` and "covers a parent" are the same.
   - Links are recorded, not followed, on both sides.
   - The `node_modules` rule is the same for one pattern.
   - Patterns with `[]{}` are unreadable for Codebase, so the task is uncacheable and cannot hit.
   - The differences all make the harness see more than Codebase records: `!` patterns, `.git` spellings and nested repositories. I made a local corpus whose task declares `outputs = ["dist/**", "!dist/cache/**"]`. The harness reported a spurious FALSE HIT on `dist/cache/b` (exit 1). That fails safe, and no overlay uses `!` (N2).
   - The `project` field of the plan is the project's directory, which I checked on a two-level repository, so patterns resolve correctly for sub-projects. No overlay has a cached output outside the root project today.
4. **The synthetic history.** `replay_commit` (`mod.rs:559-609`) gives `replay(k)` the tree of `k` plus the same overlay blobs, with `replay(k-1)` as its only parent. Its diff to the base is therefore exactly `k`'s first-parent diff, and the checkout is clean when `plan --affected` runs. Sound. On ripgrep (18 edges), `changed` stayed at or below `affected` at every commit.
5. **Secrets.**
   - `corpus.yml` grants `contents: read` only, has `persist-credentials: false`, and passes no token or secret to the replay step.
   - The harness removes TOKEN, SECRET and similar names from what `git` and `codebase` receive (`mod.rs:129-155`), and tasks get only the overlay's `pass` list.
   - `actions/setup-node` receives the default `token` input implicitly (`corpus.yml:46-49`). It is not a corpus step.
   - The diff has no secret-shaped string.
6. **Process.**
   - Tests (`c8f10f1`) come before the code. `4fe0560` reshaped helpers only: `unwrap` became `Result`, one assertion was added, none weakened; it is named in the report.
   - Every touched file is in `touches`. The mission file has only its status and Log changed.
   - No new crate: `xtask` uses workspace dependencies.
   - `examples/` is untouched.

## Notebook candidates

- N1: a measured non-reproducible path is excluded for the whole replay. If it is a task's main output, that repository is blind for the week and the run is still "clean". It is better to count such a week as not clean, or to make a measured exclusion of a cached output a finding. `docs/corpus.md` should then say how it is counted in the soak. The report should also list the measured exclusions of the first full run.
- N2: `snapshot.rs` ignores `!` patterns, `.git` spellings and nested repositories. This gives spurious false hits only (shown with `!`). Align it with `codebase_observe::Outputs` before an overlay uses `!`.
- N3: the secret scrub is a denylist (`mod.rs:129-143`). It misses `SSH_AUTH_SOCK`, `*_APIKEY`, `*_AUTH`, `DATABASE_URL` and credentials in proxy URLs. That matters for local runs only; an allowlist would be firmer.
- N4: NB-0108 N1 says the first-commit measurement cannot see incremental drift. It can, flakily, and then hides the output (N1). Correct the note.
- N5: third-party code runs in the same job that uploads the report, and could rewrite `corpus.json` or the binaries. This is inherent to one job; a separate upload job that re-checks the exit code would harden it.
- N6: the coder did not set `blocked` on the fd false hits as Stop-when says. The diagnosis holds, but the orchestrator should record the deviation.
