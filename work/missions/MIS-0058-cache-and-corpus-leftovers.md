+++
id = "MIS-0058"
title = "Cache and corpus leftovers: `cache verify` never writes into the working tree, a blind soak week is not clean, the corpus job cannot rewrite its report, the J3 checks close their last bypasses"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0056", "MIS-0057"]
decided = ["DEC-0064", "DEC-0060", "DEC-0061", "DEC-0062", "DEC-0063", "DEC-0039", "DEC-0052"]
touches = ["crates/codebase/src/cache/", "crates/codebase/tests/", "tests/fixtures/cache/", "tests/expect/cache/", "docs/cache.md", "docs/corpus.md", "xtask/src/corpus/", "xtask/tests/", "tests/fixtures/corpus/", ".github/workflows/corpus.yml", "work/notebook/", "work/runs/MIS-0058/"]
risk = "T2"
needs_owner = []
+++

## Objective

Close the open notebook notes of the cache and the corpus that touch safety or the honesty of the soak count (NB-0107, NB-0109), before the eight weeks of DEC-0064 are counted.

## Why

NB-0107 N1: `cache verify` re-runs a task in a copy of the repository, but copies a link with an absolute target as is, so the re-run writes through it into the user's working tree, which `docs/cache.md` says is only read. NB-0109 N1: a path measured non-reproducible at the first commit is excluded for the whole replay, so a week can count as clean while blind on a main output. NB-0109 N5: third-party code runs in the job that uploads the report. NB-0109 N8 and N9: the line checks of `corpus.yml` still let two spellings through. T2: `verify` runs tasks and writes files; the corpus job runs third-party code.

## Constraints

### C1. `cache verify` (NB-0107 N1, N3)

- A link inside the repository whose target is absolute and inside the repository root points, in the copy, at the same path inside the copy. A link whose target is absolute and outside the root is not followed: the task is reported as not verifiable (an existing CBK code if one fits, else a new one in the range of MIS-0056), never re-run against the outside path. Relative links stay as they are, and a relative link that escapes the copy is treated like an absolute target outside the root.
- The working tree is byte for byte unchanged after `cache verify` on a repository with such links (tree digest before and after, links and modes included).
- `docs/cache.md` says it, and says that the automatic collection runs only when a run stored something (NB-0107 N3).

### C2. The soak count (NB-0109 N1, N4)

- An output path excluded as non-reproducible is reported per commit in the report. When an excluded path is the whole output of a task, or matches every output file of a task that hit, the repository's result for that commit is `blind` (a new kind in `codebase-corpus/1`, added compatibly, or a `codebase-corpus/2` with its schema), and a week with any `blind` result is not counted as clean: the harness exits 0 but the text summary and `docs/corpus.md` say the week does not count, and the job marks it (a step summary line and an output the orchestrator reads).
- The reproducibility measure runs two uncached runs at the first commit and, in addition, one uncached rerun at the last replayed commit; a difference there is reported (`non-reproducible-late`) and makes the week not count.
- NB-0108 N1 corrected by a line in NB-0109 (or a new note) as the review asked.

### C3. The corpus job (NB-0109 N5, N8, N9)

- The report is written outside the checkout and the third-party code cannot reach it before upload: the replay runs in one job, and the report is passed to a second job (`needs`) that only downloads, checks its schema and a SHA-256 recorded by the first job's step outputs, and uploads; or another layout with the same property, argued in the report. Permissions stay `contents: read` on every job; no secret, no token.
- The J3 line checks (`xtask/tests/corpus_workflow.rs`) refuse a block scalar as the value of `uses:` or `permissions:` (NB-0109 N8) and keys whose case differs from the GitHub spelling (`Uses:`, `Permissions:`, NB-0109 N9), and still accept the committed file. They also hold the new second job to the same rules.

### C4. Common

Rules of `AGENTS.md`; no new dependency; tests first; the checks that guard a fix are run on the code before it.

## Out of scope

The stat cache (NB-0106), turning the cache on by default, Windows links in the verify copy, the snapshot matcher's alignment (NB-0109 N2), the secret scrub's denylist (NB-0109 N3), the release and install leftovers (MIS-0059).

## Context

NB-0107, NB-0108, NB-0109; `work/runs/MIS-0056/review.md`, `work/runs/MIS-0057/review*.md`; `docs/cache.md`, `docs/corpus.md`; DEC-0064.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | verify never writes outside its copy | a test in `crates/codebase/tests/` with a committed link `packages/a/side -> <repo>/shared` and a task appending to `side/side.txt`: after `cache verify` the working tree digest is unchanged; a link to an absolute path outside the root gives the not-verifiable report and no re-run; both fail on the code before |
| J2 | a blind week is not clean | `cargo nextest run -p xtask --test corpus`: a fixture whose only output is declared non-reproducible gives `blind` and "week not counted"; a fixture whose output differs at the last commit only gives `non-reproducible-late`; the report validates against its schema |
| J3 | the job | `corpus_workflow` tests: the report job layout (C3), the two new bypasses refused (each shown failing on the old checker), the committed file accepted; one `workflow_dispatch` run on `main` after merge green (the orchestrator) |
| J4 | documented | `docs/cache.md`, `docs/corpus.md`; notes NB-0107 N1 N3 and NB-0109 N1 N4 N5 N8 N9 set to fixed in their files; the full gate clean |

## Stop when

- C1 needs a change outside `crates/codebase/src/cache/` (for example in `codebase-cache`): record it and ask.
- The `blind` rule would mark every week of the current corpus as blind (a repository whose main output is non-reproducible): record which and ask whether to drop that repository.

## Log

- 2026-12-05, orchestrator: contract written under the owner's delegation (owner in chat, 2026-12-05: "continue en autonomie et termine"), from NB-0107 and NB-0109. `ready`.
- 2026-12-05, coder: started on `claude/project-thread-dao92l` from `40adf0c`. No spike. `running`.
- 2026-12-05, coder: J1 to J4 done (`1d8d4aa`..`4117692`), report in `work/runs/MIS-0058/report.md`. CI 47509833929 green; `corpus.yml` dispatched on the branch, run 47509663604 green, 15 repositories, no blind commit, `soak: week counted`. `tests/corpus/codebase-corpus-1.json` regenerated outside `touches` (C2 needs it; additions only). `review`.
- 2026-12-05, orchestrator: `tests/corpus/codebase-corpus-1.json` (regenerated, lines added only) accepted outside `touches`, under the owner's standing authorisation of 2026-12-05 in chat ("je t'autorise, tout ce que tu as besoin"); the reviewer checks the diff only adds fields.
- 2026-12-05, coder: fix round 1 (`0243d82`..`8b57b76`) for B1 (aliased file link) and B2 (the replay runs as a user `corpus` proven unable to reach the runner), `work/runs/MIS-0058/fix-round-1.md`. CI 47515524337 green; corpus dispatch 47515522880 green, week not counted (`mdx .#format` blind, NB-0112 N2).
- 2026-12-05, reviewer: `review-2.md`, verdict valid. `done`.
