+++
id = "DEC-0051"
title = "Three-way text merge: imara-diff 0.2.0 with a diff3 written in codebase-update"
kind = "tech"
status = "accepted"
supersedes = []
affects = []
+++

## Question

TC-04 (`design/11` §12): which engine merges three texts line by line, with the conflict markers of git, and produces unified diffs?

## Options

a. `git merge-file -p` and `git diff --no-index` as subprocesses (the baseline; DEC-0046 already depends on `git`).
b. `diffy` 0.5.2 (MIT OR Apache-2.0), its `MergeOptions::merge`.
c. `imara-diff` 0.2.0 (Apache-2.0) for the two diffs, with the diff3 and the refinement of conflicts written in `codebase-update`.
d. `gix-merge`: not tried, as the mission says (only if b and c fail; DEC-0046 chose not to add gix).

## Spike result (MIS-0010, 2026-11-23, Linux x86_64, 4 vCPU Xeon 2.10 GHz, git 2.43.0, rustc 1.93.0)

Method. A generator with a fixed seed (20261123) produces 1,000 cases: a base of 20 to 400 lines, and two sides made of independent edits (400 cases), adjacent edits (100), overlapping edits (100), the same edit on both sides (100), moves of blocks (100), empty files (100) and a missing final newline (100). Each candidate merges the 1,000 cases and the result is compared with `git merge-file -p -L yours -L base -L upstream` run with `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` and `-c merge.conflictstyle=merge`. git 2.43.0 has no `--diff-algorithm` option on `merge-file` (it uses Myers), so the candidates run Myers too. 330 of the 1,000 cases conflict in git.

| Gate | git (baseline) | diffy 0.5.2 | imara-diff 0.2.0 + own diff3 |
| --- | --- | --- | --- |
| 1 licence, `cargo deny` allow list | n/a (no crate) | MIT OR Apache-2.0: accepted | Apache-2.0: accepted; its tree is hashbrown 0.15.5 (MIT OR Apache-2.0), foldhash (Zlib), memchr (Unlicense OR MIT) |
| 2 builds on rustc 1.93.0, exact version | n/a | yes, `=0.5.2` | yes, `=0.2.0` |
| 3 git's marker format | yes, 1,000 of 1,000 | yes, but the labels are fixed (`ours`, `theirs`), rewritten after the merge | yes, 1,000 of 1,000 |
| 4 same conflict or not as git on 100 % | by definition | **no: 4 of 1,000 differ** | **yes: 1,000 of 1,000** |
| 4 byte-identical on at least 95 % | by definition | 984 of 1,000 (98.4 %) | **1,000 of 1,000** |
| 5 identical on Linux, macOS, Windows | **not known**: depends on the installed git | pure Rust, to be confirmed by CI | pure Rust, to be confirmed by CI |
| 6 1,000 merges of 200 lines, one thread, release | **2.36 to 2.39 s** (a process per merge) | 24 to 35 ms | 24 to 35 ms |

Extra evidence for the chosen candidate, not part of the gates: 9,000 more cases (seeds 1, 2 and 3, 3,000 each) agree on conflict or not in 9,000 of 9,000 and on the bytes in 8,999 (one difference, an ambiguity of the Myers diff in an independent-edits case). `--ours` and `--theirs` match `git merge-file --ours` and `--theirs` byte for byte on 2,000 more cases. Differences of diffy: it has no zealous refinement of the same shape, and a different diff, so it keeps or splits conflicts in places git does not.

## Choice

**imara-diff 0.2.0 with a diff3 written in `codebase-update`**, exact pin `=0.2.0`, features `default-features = false`. It is the only candidate that passes gate 4, it needs no process, and it does not depend on the installed git. The diff3 follows git's behaviour (conflicts when two changes overlap or touch, identical changes are taken once, then conflicts are refined line by line and conflicts at most three lines apart, or apart by lines with no letter or digit, are joined), written from the behaviour and checked against `git merge-file` by the differential test, not copied from git. Postprocessing of hunks is `postprocess_no_heuristic` (sliders moved down as far as possible, hunks merged), which is what git does without the indent heuristic.

The baseline fails gate 6 (more than two seconds for 1,000 merges, a process each), and its Windows and macOS behaviour is only known through whatever git is installed. diffy fails gate 4 and offers a string result with fixed labels, no conflict ranges and no way to take one side.

## NOT verified

Gate 5 on macOS and Windows: the code is pure Rust with no platform dependence in the engine; the differential test (`merge_differential`) runs in CI on the three systems and decides it. The corpus is synthetic (names of Greek letters and a few common lines), not a replay of real updates.

## Reversibility and revisit

Reversibility: H, the engine is behind the functions of one module of `codebase-update`. Revisit when: the fleet shows merges that differ from what git would give and users notice (then run the differential test on a corpus of real updates), or `imara-diff` is no longer maintained.

## Source

Spike TC-04 of `work/missions/MIS-0010-three-way-merge.md`. DEC-0014 and DEC-0046 are not edited.
