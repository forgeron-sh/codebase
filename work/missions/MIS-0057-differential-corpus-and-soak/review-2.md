# MIS-0057 review, round 2 (reviewer, full lane)

Reviewed head `37b91d75caaaf51c05a9a89309a488340a25b6b6`, branch `claude/project-thread-dao92l`. The fix round is `90e12e7` (tests), `5e95999` (checker) and `37b91d7` (docs), on top of the round-1 review `f2e90c5`.

**Verdict: not valid.** B1 of round 1 is fixed for the 13 spellings it named. The fix brings in a regression (B2): an unpinned action passes the new checker in ordinary block style, where the old checker refused it.

## Blocking findings

**B2. `xtask/tests/corpus_workflow.rs:139-140` and `:179`: after a block scalar opened by a sequence item, the sibling keys of the same step are skipped, so an unpinned `uses:` passes.** For `      - name: >-`, the scalar's opener indent is the indent of the `-` (6). Every later line indented more than 6 is skipped as scalar content. But the step's keys are at indent 8, so they are skipped too. YAML ends the scalar at the first line indented less than its content (10 here). This edit of the committed `corpus.yml`, inserted before `- name: Install Node`, returns **no problem**:

```yaml
      - name: >-
          Check out the corpus tools
        uses: actions/checkout@v4
        with:
          persist-credentials: true
```

- PyYAML parses it as one step with `uses: actions/checkout@v4`.
- The old checker (`f2e90c5`) refused it: "line 48: `actions/checkout@v4` is not pinned by a 40-hex commit".
- The same applies to `- if: >-`, `- run: |` or any other block scalar placed before `uses:` in a step. Multi-line `if:` is common.

This makes J3's line "fails when `corpus.yml` ... uses an action not pinned by a 40-hex commit" false for a natural edit. It also weakens a check that held before the fix.

The fix is to set the scalar's opener to the indent of its key, not of the line: the line's indent plus the width of each `- ` prefix. The alternative is to end the scalar at the first line indented less than its first content line. Either fix needs a test with the case above.

## B1 of round 1, re-verified

I fed edited copies of `corpus.yml` to the head's `problems()` from a scratch crate in `/tmp`. The crate `include!`s the test file. I did the same with the `f2e90c5` checker.

| Round-1 case | Head | `f2e90c5` |
| --- | --- | --- |
| (D) no top-level `permissions:`, plus a second job without a block | refused | passed |
| (C) `toJSON(secrets)`, `secrets['X']`, `SECRETS.X`, `github['token']`, `toJSON(github)`, `GITHUB.TOKEN`, `github.*`, `github . token` | refused | passed |
| (B) `- { uses: actions/checkout@v4 }` | refused | passed |
| (A) a flow-style job with `permissions: write-all` | refused | passed |
| (F) `- "uses": …`, `- 'uses': …` | refused | passed |

The new tests against the old checker: in a worktree of `f2e90c5` (with its own `CARGO_TARGET_DIR`), with the test file of `90e12e7`, `cargo test -p xtask --test corpus_workflow` gives 5 passed and 5 failed. The 5 that fail are the 5 new tests, so every new test fails on the old code.

**The changed old test.** In `a_secret_or_the_token_fails`, only the needle changed, from ``names `secrets.` `` to ``names the `secrets` context``, which is the new message. The edit (`SOME: ${{ secrets.SOME }}`) and the two token cases are unchanged, so the assertion is not weakened.

`90e12e7` only adds lines; its parent is `f2e90c5`, and it compiles (the old-worktree run above is that tree). `5e95999` is the head's test file.

## Commands

- **CI.** The `ci` run on `37b91d7` is [47440654149](https://github.com/forgeron-sh/codebase/actions/runs/47440654149). Its job `check (ubuntu-24.04)` (145417403515) is green: Format, Clippy, Tests ("1921 tests run: 1921 passed, 11 skipped"), and both "Codebase checks itself" steps. The 10 `xtask::corpus_workflow` tests pass there.
- **The new tests at the head.** `cargo test -p xtask --test corpus --test corpus_manifests --test corpus_workflow` gives 4 + 8 + 10 passed.
- **The committed `corpus.yml`** passes (`the_committed_workflow_passes`, and the scratch crate). The temporary edits of each kind J3 names (permission, `secrets.`, `GITHUB_TOKEN`, unpinned tag, short sha and branch) still fail, in the existing tests.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | unchanged since round 1 (`corpus_manifests`, 8 tests) | yes |
| J2 | unchanged since round 1 (`corpus`, 4 tests) | yes |
| J3 | `xtask/tests/corpus_workflow.rs` (10 tests) | **no: B2**. The dispatch run is still the open item after merge (round 1) |
| J4 | unchanged; full gate green in 47440654149 | yes |

## What I tried to break, and what happened

I ran 40 edited copies of `corpus.yml` through the head checker. For each one that passed, PyYAML 6.0.3 confirmed what it parses to.

- **Refused, correctly:**
  - an anchor on the top-level block (`permissions: &p`);
  - a merge key `<<: *j` that brings in `permissions: write-all`;
  - `permissions: *w` and `contents: *w`;
  - `secrets` in a plain multi-line scalar, a folded scalar or a `run: |` script;
  - `secrets: inherit` on a reusable-workflow job;
  - `container:` and `services:` credentials naming `secrets` or `github.token`;
  - `docker://` actions;
  - `uses: …@<sha>#v4`;
  - `permissions :` and `contents : write`, extra spaces, odd indentation, `{contents: write}`, `read-all`, a second `permissions:` later in the job;
  - a second YAML document after `---` that holds a job with `write-all`;
  - a bare CR (`\r`) inside a `permissions` block. The joined line is not `contents: read`.
- **Passed, harmless:**
  - a leading `---` and a trailing `...`;
  - a comment after `contents: read`;
  - a job-level `uses:` of a reusable workflow pinned by 40 hex. It inherits `contents: read` and gets no secret.
- **Passed, and the parsed workflow breaks C3. Non-blocking: deliberate obfuscation, and all of them pass `f2e90c5` too:**
  - (O1) node properties on a key:
    - `- &a uses: actions/checkout@v4` and `- !!str uses: actions/checkout@v4` give an unpinned action;
    - `!!str permissions: write-all` gives the job `write-all`;
    - an alias key, `*k : write-all` with `KEY: &k permissions` in the top-level `env`, also gives `write-all`.
  - (O2) double-quoted escapes:
    - `"${{ \x73ecrets.SOME }}"` and `"${{ secr\` (newline) `ets.SOME }}"` parse to `${{ secrets.SOME }}`;
    - `"${{ github.token }}"` parses to `github.token`.
  - (O3) a bare CR or a NEL (`\x85`) as a line break, `- run: echo hi\r      - uses: actions/checkout@v4`. Rust's `lines()` does not split there, so the checker misses the unpinned action; YAML parsers (PyYAML) do split. Not tried on GitHub's own parser. In a web diff this is the least visible.

  Each of these is cheap to refuse with line checks, and is worth doing in the same round as B2:
  - refuse a key that starts with `&`, `*` or `!`;
  - refuse `\` inside a double-quoted scalar;
  - refuse `\r`, `\u{85}`, `\u{2028}` and `\u{2029}` anywhere in the text.

## Scope

- The fix touched `xtask/tests/corpus_workflow.rs`, `work/runs/MIS-0057/fix-round-1.md`, and one Log line of the mission. All three are inside `touches`, apart from the Log, which the process allows.
- No decision, no mission contract field and no dependency changed.
- `examples/` and `.github/workflows/corpus.yml` are untouched.
- No secret-shaped string appears in the diff.

## Notebook candidates

- N7: a line checker of YAML will keep finding new spellings (O1 to O3, B2). A test that parses `corpus.yml` with a pinned YAML dev-dependency, next to the line checks, would end this class. That is a contract change (J3 says "no YAML dependency"), so it is for the owner.
- N8: the round-1 notebook candidates N1 to N6 are still open, left to the orchestrator.
