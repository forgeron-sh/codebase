# MIS-0057 review, round 3 (reviewer, full lane)

Reviewed head `a7bc29aea40422668325f7a0e95d2a6fc4485c58`, branch `claude/project-thread-dao92l`. Fix round 2 is `e2890e7` (tests), `1a10f13` (checker) and `a7bc29a` (docs), on top of the round-2 review `1c1c9d6`. This is the last round the flow allows.

**Verdict: valid.** B1 (round 1) and B2 (round 2) are fixed, and I found no new blocking finding. The one bypass left that a YAML parser confirms is a block scalar as the value of `uses:` or `permissions:` (N9 below). It is a deliberate spelling, and the `1c1c9d6` checker misses it too, so it is a notebook candidate. The owner may weigh it before the merge.

## Blocking findings

None.

## B1 and B2, re-verified from my own code

I built a scratch crate in `/tmp` that `include!`s the test file of the head, of `1c1c9d6` and of `4fe0560` (the mission's first checker). It feeds each one edited copies of the committed `corpus.yml`. PyYAML 6.0.3 is the oracle for what each copy grants.

- **B2.** The head refuses `- name: >-`, `- if: >-`, `- name: |1`, `- run: |` with deeper `x: |` lines, and a `- |` sequence item, each followed by `uses: actions/checkout@v4` at the step's indent. PyYAML reads an unpinned step in each. `1c1c9d6` passes all of them except the `- |` item.
- **B1.** Every spelling of round 1 is still refused: no top-level block plus a second job, `toJSON(secrets)`, `github['token']`, flow steps and jobs, and quoted keys. Also refused: a second job with `permissions: write-all`, a duplicate top-level `permissions:`, an extra entry (`id-token: write`, or `actions: write` after a comment line), a job-level `uses:` at `@main`, `$GITHUB_TOKEN`, `${{ github.token }}` and `${{ secrets.SOME }}`.
- **Random edits.** I generated 20,000 edited copies (4 seeds × 5,000), with a step or a job-level key holding a block scalar. The headers were `|` or `>` with any indicator and chomping, followed by blank lines, comments and text at varied indents. Then came an unpinned `uses:` or a non-read `permissions:`. Of these, 3,564 parse, and 1,736 grant something C3 forbids. The head refuses all 1,736. `1c1c9d6` passes 493 of them.

## Commands

- **CI.** The `ci` run on `a7bc29a` is [47442672373](https://github.com/forgeron-sh/codebase/actions/runs/47442672373) (success). Its job `check (ubuntu-24.04)` (145424294387) is green: Format, Clippy, Tests ("1927 tests run: 1927 passed, 11 skipped"), and both "Codebase checks itself" steps. All 16 `xtask::corpus_workflow` tests pass there.
- **At the head.** `cargo test -p xtask --test corpus --test corpus_manifests --test corpus_workflow` gives 4 + 8 + 16 passed.
- **The new tests against the old checker.** In a worktree of `1c1c9d6` with its own `CARGO_TARGET_DIR` and the test file of `e2890e7`, `cargo test -p xtask --test corpus_workflow` gives 10 passed and 6 failed. The 6 failures are exactly the 6 new tests. This tree is `e2890e7`'s file on its parent's checker, so `e2890e7` compiles on its own.
- **The committed `corpus.yml`** passes (`the_committed_workflow_passes`, and the scratch crate). Each J3 kind of temporary edit still fails, both in the existing tests and in the scratch crate: `contents: write`, an extra permission, `secrets.`, `GITHUB_TOKEN`, a tag, a short sha and a branch.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | unchanged (`corpus_manifests`, 8 tests) | yes |
| J2 | unchanged (`corpus`, 4 tests) | yes |
| J3 | `xtask/tests/corpus_workflow.rs` (16 tests); B1 and B2 fixed; N9 is a notebook candidate | yes. The dispatch run is still the open item after merge (round 1) |
| J4 | unchanged; full gate green in 47442672373 | yes |

## Scope and assertions

- **Files.** Round 2 touched only `xtask/tests/corpus_workflow.rs`, `work/runs/MIS-0057/fix-round-2.md` and one Log line of the mission. All are inside `touches`, and the Log line is allowed by the process. No decision, no contract field, no dependency, no `examples/` and no `.github/workflows/corpus.yml` changed. No secret-shaped string appears.
- **The test commit.** `e2890e7` only adds lines.
- **The checker commit.** The hunks of `1a10f13` are all above `the_committed_workflow_passes` (lines 113 to 300), so every deletion is checker code. No test or assertion changed. The report says so too.

## What I tried to break, and what happened

- **Refused, correctly:** everything listed above; `uses:` with its value on the next line (plain); `uses:<TAB>…`; `uses   : …`; a blank line of 16 spaces before a shallower first line (PyYAML errors).
- **Passed, and the parsed workflow breaks C3:**
  - **N9: a block scalar as the value of `uses` or `permissions`.**
    - The cases: `uses: >-` (or `|-`) with `actions/checkout@v4` on the next line, and a job's `permissions: >-` with `write-all` on the next line. PyYAML gives an unpinned step and a `write-all` job.
    - Where it comes from: at `xtask/tests/corpus_workflow.rs:295`, the block-scalar branch `continue`s before the `uses` check (`:312`) and the `permissions` check (`:317`), and the content line is then skipped.
    - The old checkers: `1c1c9d6` passes these edits too. `4fe0560` refused them; it had no block-scalar handling. So this is a regression of round 1 (`5e95999`), not of round 2.
    - Why it does not block: nobody writes a one-token value as a folded scalar except on purpose, and `@v4` and `write-all` stay in plain sight. Under the launch's rule (deliberate, and missed by the old checker), it is a notebook candidate.
    - The fix is one line: refuse a block scalar as the value of `uses` or `permissions`.
  - **N10: capitalised keys.** `- Uses: actions/checkout@v4` and `Permissions: write-all` pass all three checkers. I did not check whether GitHub matches keys case-insensitively. If it does, this bypasses J3, and the checks could lowercase the key.
- **Legitimate edits:**
  - **Pass:** a multi-line `run: |` script with a comment, an empty line and deeper lines; an `if: >-`; comments between steps; a quoted `name: "Step: one"`; `${{ github.sha }}`.
  - **Refused (N11, non-blocking):**
    - comments or names holding the words "GitHub" or "secrets". Examples: `# GitHub runs this step…`, `name: Upload to GitHub`, `# This step needs no secrets.` `1c1c9d6` refused these too;
    - a pinned action written quoted, `uses: '…@<40 hex>'`;
    - a backslash in a double-quoted `run:`. This one is new in round 2.

## After three rounds

This is round 3, the last one the flow allows. The verdict is `valid`, so the mission does not go to `blocked` on this review. The owner decides on N7 and N9 to N11.

## Notebook candidates

- N7 (from round 2) stands: a parse with a pinned YAML dev-dependency would end this class. That is a contract change, for the owner.
- N9: refuse a block scalar as the value of `uses` or `permissions` (`corpus_workflow.rs:295`). It is a regression of `5e95999` against `4fe0560`.
- N10: check whether GitHub matches workflow keys case-insensitively. If it does, compare keys lowercased.
- N11: the word check refuses "GitHub" and "secrets" in comments and names. A quoted pinned `uses:` and a backslash in a double-quoted scalar are also refused. Future edits will hit these false refusals.
- N8 (round-1 N1 to N6) is still open, left to the orchestrator.
