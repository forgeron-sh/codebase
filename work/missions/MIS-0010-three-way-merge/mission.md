+++
id = "MIS-0010"
title = "Three-way text merge with git-compatible markers, spike TC-04"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0009"]
decided = ["DEC-0014", "DEC-0046"]
touches = ["crates/codebase-update/", "crates/codebase-vcs/", "tests/fixtures/merge/", "Cargo.toml", "Cargo.lock", "deny.toml", "xtask/src/selftest.rs", ".github/workflows/ci.yml", "design/14-decisions-log.md", "work/decisions/"]
risk = "T1"
needs_owner = []
+++

## Objective

A pure function merges three texts, `o` (base), `w` (yours) and `n` (upstream), line by line, and returns the merged text or the conflicts, with conflict markers in git's format. The same module produces a unified diff of two texts. The engine is chosen by the spike TC-04.

## Why

The three-way merge is what makes `update` keep local changes (DEC-0014). Users resolve conflicts in editors that understand git's markers, and agents have seen git's markers far more than any other: the output must look like git's.

## Constraints

- The function covers the file-level cases of `design/04` §5.2 (`three_way`) and the line-level merge (`diff3_merge`). Inputs are UTF-8 texts; a side that is not valid UTF-8 or contains a NUL byte makes the result a **binary conflict** (no markers; the caller decides what to write, MIS-0012).
- Markers: `<<<<<<< <label of w>`, `=======`, `>>>>>>> <label of n>`, each at the start of a line, the labels given by the caller (MIS-0012 uses `yours` and `upstream <layer>@<version>`). No base section in the markers (the base is given to agents as a file, MIS-0016).
- Conflict styles, all from the same merge: `markers` (default), `rej` (the non-conflicting hunks are merged, each conflicting hunk keeps `w`'s lines, and the rejected hunks are returned as a unified diff from `o` to `n` with headers `--- a/<path>` and `+++ b/<path>`), `ours` (conflicting hunks take `w`), `theirs` (conflicting hunks take `n`).
- The result lists, for each conflict, the line range it occupies in the merged text (1-based, inclusive), for the summary and the guide.
- Line endings: the merge works on LF. When `w` uses CRLF and `o` and `n` use LF (a working tree checked out with `core.autocrlf`), `w` is merged as LF and the result is written back in CRLF; a text with mixed endings is merged as it is. A missing final newline on one side is kept as git keeps it.
- Unified diff: `-U3`, hunks in git's format (`@@ -a,b +c,d @@`), used by `--dry-run` (MIS-0012) and by the guide (MIS-0016).
- Deterministic: the same inputs give the same bytes on Linux, macOS and Windows. If the engine is `git` (the baseline), it runs with no user or system configuration (`GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL` to an empty file, `-c` for every option it depends on), lives in `codebase-vcs` (DEC-0046), and `codebase-update` calls it through a trait; `deny.toml` and its self-test are updated for the new edge.
- No GPL, AGPL or LGPL dependency; exact version pinned; library code without `unwrap`, `expect`, `panic` or indexing.

## Spikes

- **TC-04 three-way text merge** (`design/11` §12). Baseline: `git merge-file -p` and `git diff --no-index` as subprocesses (DEC-0046 already depends on `git`). Candidates: `diffy` (pure Rust merge with conflict markers), `imara-diff` with a diff3 written here, and `gix-merge` only if the other two fail (DEC-0046 chose not to add gix; adding it would need a new decision). Task: a generator with a fixed seed produces 1,000 merge cases (texts of 20 to 400 lines; insertions, deletions, edits, moves of blocks, adjacent and overlapping edits on both sides, identical edits, empty files, missing final newline); each candidate merges them, and the result is compared with `git merge-file -p -L yours -L base -L upstream` (the git version is recorded; `--diff-algorithm` set the same way on both sides when git offers it). Gates: (1) licence accepted by `cargo deny check licenses` with the repository's allow list; (2) builds on rustc 1.93.0 (`rust-toolchain.toml`) at an exact version; (3) git's marker format on every case; (4) conflict or no conflict the same as git on 100 % of the 1,000 cases, and byte-identical merged output on at least 95 %, every difference listed in the Log with its case; (5) identical output on Linux, macOS and Windows (the differential test runs in CI on the three systems); (6) 1,000 merges of 200-line texts in under 1 s on one thread, release build, measured and recorded. Rule: keep the baseline unless a candidate passes every gate; if both the baseline and a pure Rust candidate pass, prefer the pure Rust one (no process per file, no dependency on the installed git's version). Record the table of results in the Log and the choice in a new `tech` decision (next free number), pinned version included; `design/14-decisions-log.md` gets its row. DEC-0014 and DEC-0046 are not edited.

## Out of scope

Merging inside regions and structured patches (MIS-0011). Writing files, sidecars and choosing the labels (MIS-0012). Word-level or semantic merges. Moved-block detection beyond what the chosen diff does.

## Context

`design/04` §5.2, §5.3; `design/11` §12 (TC-04), §6; DEC-0046; the Log of MIS-0005 for how a spike is recorded (method, versions, measures, what was not run).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the spike is run and recorded | the Log holds the table of TC-04 (candidates, versions, the six gates, the measured times, the differing cases); a new `tech` decision names the engine and its exact version; DEC-0014 and DEC-0046 are unchanged (`git diff` of their files is empty) |
| J2 | the merge is right on hand-written cases | `cargo nextest run -p codebase-update --test merge`: each case under `tests/fixtures/merge/<case>/` holds `base`, `yours`, `upstream` and the expected `markers`, `rej` (merged text and `.rej` diff), `ours`, `theirs` outputs and conflict ranges; at least these cases: the nine file-level cases of `design/04` §5.2, a clean merge of edits far apart, adjacent edits, overlapping edits, the same edit on both sides, a deletion against an edit, a missing final newline, `yours` in CRLF, an empty base, a binary side, a text of 10,000 lines |
| J3 | the merge agrees with git | `cargo nextest run -p codebase-update --test merge_differential --run-ignored only`: the 1,000 generated cases (fixed seed) meet gate 4 against the installed `git merge-file`; CI runs this step on Linux, macOS and Windows |
| J4 | unified diffs are right | `cargo nextest run -p codebase-update --test diff`: the diffs of the hand-written cases (`base` against `upstream`) equal stored expected files, and their hunks equal those of `git diff --no-index -U3` with the same algorithm |

## Stop when

No candidate, the baseline included, passes gates 1 to 5: record the measures and stop; the owner decides (DEC-0014 says markers users' editors understand). The baseline passes and is chosen, but `git merge-file` gives different bytes on two systems in CI: record the cases and stop.

## Log

- 2026-11-23, spike TC-04 (J1), run first. Linux x86_64, 4 vCPU Intel Xeon 2.10 GHz, git 2.43.0, rustc 1.93.0. The harness is a throwaway Rust program outside the repository; the generator (seed 20261123) is re-created in `crates/codebase-update/tests/` for J3. Method: 1,000 cases (400 independent edits, 100 each of adjacent, overlapping, identical, moves, empty files, missing final newline; bases of 20 to 400 lines), each merged by the candidate and by `git merge-file -p -L yours -L base -L upstream` with `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, `-c merge.conflictstyle=merge`. git 2.43.0 has no `--diff-algorithm` on `merge-file`: it merges with Myers, so the candidates use Myers. 330 of the 1,000 cases conflict in git.

| Gate | git baseline | diffy 0.5.2 | imara-diff 0.2.0 + own diff3 |
| --- | --- | --- | --- |
| 1 licence | n/a | MIT OR Apache-2.0, accepted | Apache-2.0 (tree: hashbrown, foldhash, memchr), accepted |
| 2 rustc 1.93.0, exact pin | n/a | builds, `=0.5.2` | builds, `=0.2.0` |
| 3 git's marker format | 1,000 of 1,000 | yes, labels fixed to `ours` and `theirs` (rewritten after the merge) | 1,000 of 1,000 |
| 4 conflict or not like git, 100 % | reference | NO, 4 differ (cases 73, 99, 427, 712) | yes, 1,000 of 1,000 |
| 4 bytes identical, at least 95 % | reference | 984 of 1,000; the 12 others are cases 35, 66, 147, 236, 269, 270, 303, 412, 456, 467, 477, 726 | 1,000 of 1,000, no difference to list |
| 5 identical on three systems | not known (installed git) | pure Rust, CI decides | pure Rust, CI decides |
| 6 1,000 merges of 200 lines, one thread, release | 2.36 to 2.39 s (3 runs) | 24 to 35 ms (3 runs) | 24 to 35 ms (3 runs) |

By kind, diffy differs (bytes, conflict) on adjacent 0, empty 0, final-newline (1, 1), identical (4, 0), independent (3, 2), moves (3, 1), overlapping (1, 0). The chosen candidate was also run on 9,000 more cases (seeds 1, 2, 3): same conflict or not on 9,000, same bytes on 8,999 (one Myers tie in an independent-edits case), and `--ours` and `--theirs` against `git merge-file --ours` and `--theirs` on 2,000 cases: all identical. Choice: imara-diff 0.2.0 (pure Rust, no process), recorded in DEC-0051 with the table; `design/14-decisions-log.md` has its row. DEC-0014 and DEC-0046 are untouched. Gate 5 is UNVERIFIED until the CI of the three systems runs J3.

- 2026-11-23, milestones. J1 spike: above, DEC-0051 (`tech`, accepted), row in `design/14-decisions-log.md`; `git diff` of DEC-0014 and DEC-0046 is empty. The checks and fixtures were written by hand and committed first (8a6ac5a), the code after (the `feat(update)` commit); no frozen check was edited and none had a wrong expectation. As an independent control, the hand-written `markers`, `ours`, `theirs`, `merged` and `diff` files were also compared with `git merge-file` and `git diff --no-index` run by hand before the code existed: all equal. J2 `merge` (24 cases and 6 more checks, among them the nine file-level cases, a text of 10,000 lines built line by line, CRLF, binary, empty base, missing final newline), J3 `merge_differential --run-ignored only` (1,000 of 1,000 same conflict or not, 1,000 of 1,000 byte-identical, git's marker format on every case, and `--ours` and `--theirs` against git on every fifth case; 4.8 s on Linux, a process per case) and J4 `diff` (13 stored diffs equal to the hand-written files and to the hunks of `git diff --no-index --no-indent-heuristic --diff-algorithm=myers -U3`) pass on Linux. Measured in the crate itself, release build, one thread: 1,000 merges of 200 lines in 24 to 26 ms (3 runs), so gate 6 holds for the code as shipped, not only for the spike harness.
- Where the code is. `crates/codebase-update/src/merge.rs` (`three_way`, `diff3_merge`, `ConflictStyle`, `MergeOptions`, `Merged`, `LineRange`, `FileMerge`) and `src/diff.rs` (`unified_diff`); `imara-diff` 0.2.0 (`default-features = false`) is the only new dependency, banned outside `codebase-update` by `deny.toml` with two fixtures in `xtask lint-selftest`; CI runs the differential test on the three systems (new step in `.github/workflows/ci.yml`). `codebase-vcs` is untouched: the baseline `git` engine was not chosen, so nothing calls `git` outside tests.
- Interpretations and deviations, honestly. (1) `rej`: the merged text is yours at each conflict, so it equals the `ours` text; the rejected diff holds the unified diff (base to upstream, `--- a/<path>`, `+++ b/<path>`) of the upstream changes that conflicted, taken before the conflict is refined, with the context of the base. (2) A conflict range is the marker lines for `markers`; for `rej`, `ours` and `theirs` it is the lines the chosen side put in the text, and `end = start - 1` when that side is empty. (3) A file that does not exist as base, with different texts on both sides, is merged with an empty base (git's add/add); a modify/delete conflict and a binary conflict return a variant (`DeletedUpstream`, `DeletedLocally`, `Binary`) whatever the style, because the caller chooses what to write (MIS-0012). Binary is decided when a merge is needed; a binary file taken whole (`w == o`, `n == o`, `w == n`) is not a conflict. (4) CRLF: `yours` is merged as LF and written back in CRLF only when every line ending of `yours` is CRLF and neither `base` nor `upstream` has a CRLF; anything else is merged as it is. (5) Unified diffs carry git's default heading after `@@` (the nearest line above the hunk that starts with a letter, `_` or `$`, 80 bytes at most, cut at a character boundary, which differs from git only for a non-ASCII line longer than 80 bytes) so that the hunks equal git's. (6) `tests/fixtures/merge/.gitattributes` marks the `binary-*` and `crlf-*` cases `-text`, otherwise `* text=auto eol=lf` would rewrite their bytes on Windows. (7) The label of upstream is given whole by the caller (`upstream base@3.3.0` in the fixtures); MIS-0012 chooses the labels. (8) `has_alphanumeric` of the join rule looks at ASCII only, as git does. (9) `imara-diff` has `assert!` and `unsafe` inside its own code; ours stays under the workspace lints.
- Full battery on Linux (rustc 1.93.0, cargo-nextest 0.9.152, cargo-deny 0.21.0 installed from the pinned versions): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `env -u CODEBASE_REQUIRE_DELEGATE_TOOLS cargo nextest run --workspace` (451 passed, 7 skipped: the dependency-cruiser and gitleaks tests and the ignored differential test, which was run apart), `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `cargo run -p codebase -- check --strict` (0 errors, 0 warnings) and `rules test tests/fixtures/rules/` (22 rules, 0 failed) all pass.
- 2026-11-23, review by the parent session: the CI of the pull request ran green on Linux, macOS and Windows, so gate 5 and J3 are verified on all three. Still UNVERIFIED: the dependency-cruiser and gitleaks tests locally, and the points below (the engine is pure Rust, the generator has no platform dependence, the tests build their git configuration from an empty file); the dependency-cruiser and gitleaks tests; the corpus is synthetic, not a replay of real updates (DEC-0051 says when to revisit).
