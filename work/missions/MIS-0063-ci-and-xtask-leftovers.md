+++
id = "MIS-0063"
title = "CI and xtask leftovers: scope counts every job, the corpus and release checkers close their known bypasses, NB-0100 decided"
initiative = "INI-0010"
status = "review"
depends_on = []
decided = ["DEC-0065", "DEC-0066"]
touches = [".github/workflows/scope.sh", ".github/workflows/ci.yml", ".github/workflows/corpus.yml", ".github/workflows/release.yml", "xtask/src/", "xtask/tests/", "docs/ci.md", "docs/corpus.md", "docs/release.md", "work/notebook/", "work/runs/MIS-0063/"]
risk = "T2"
needs_owner = []
+++

## Objective

Close the CI-file and xtask points that the reviews of MIS-0053, MIS-0058 and MIS-0059 left open, without touching `crates/`, `layers/` or the cache:

- a reduced run of `ci` can cite only a run whose every job succeeded, `checks-report` included (NB-0103 N5);
- the line checker of `corpus.yml` refuses a permission change that reopens the runner's file commands after the proof step, and no longer refuses harmless environment names (NB-0112 N1, N8); `corpus --check-report` recomputes `soak` from the report's own records instead of trusting it (N6);
- the allowlist checker of `release.yml` is no longer bypassable by `$'...'`, `printf -v`, `@P`, `test -v`, the numeric operators of `[` or `set -x`, and `gh release create` is accepted only with the arguments the workflow uses (NB-0113 N1, N3);
- NB-0100 is answered: the owner's "CI on several runners" is measured against the threshold the note itself sets, and the answer is written down.

## Why

The owner asked on 2026-12-05 to harden the CI and xtask. These checkers guard the two workflows that publish a release and replay untrusted code as a user; their review slips are the ones that matter. NB-0103 N6 (check-run links), N7 (`check.yml` checks the contract twice) and N8 (a deleted `check` workflow) live in `crates/` and `layers/`, outside this mission by the owner's scope (CI files and xtask only); they stay open and are named in the notebook note of this mission.

## Constraints

- No change in `crates/`, `layers/`, `schema/`, `tests/corpus/`, the cache crates or `.github/actions/` (another mission owns the setup action and edits `.github/workflows`: rebase on `main` before the first push and before `review`; keep the diff to the lines a milestone needs).
- `scope.sh` keeps its contract: it always exits 0 once the verdict is written, and an unreadable answer is `full`.
- The checkers are review slips guards, not a sandbox (NB-0113 N1: whoever edits `release.yml` can edit the checker). Prefer refusing a construct to parsing it: where a shell feature cannot be read with a line scan, refuse the feature.
- AGENTS.md rules apply to `xtask/src/` (no `unwrap`, `expect`, `panic`, indexing); the tests of `xtask/tests/` are not library code.
- Each fixed point has a test that fails on the old code (the checkers' tests are cheap: run them on the old code through `git stash` or a scratch worktree, and say which failed).

## Out of scope

- NB-0103 N6, N7, N8, N9 (need `crates/` or `layers/`), NB-0112 N3, N4, N5 (`verify`, in `crates/`), N7, N9, NB-0113 N2, N4.
- Splitting `check` into several jobs (NB-0100 option B), and turning macOS or Windows on (owner, 2026-12-03). Not before a measured need (M4).

## Context

NB-0103 (N5), NB-0112 (N1, N6, N8), NB-0113 (N1, N3), NB-0100. Files: `.github/workflows/scope.sh` and `xtask/tests/scope.rs`; `xtask/tests/corpus_workflow.rs` (`isolation_problems`, the env-name rule) and `xtask/src/corpus/mod.rs` (`--check-report`, around line 150); `xtask/tests/release_workflow.rs` (`commands()`, `foreign_code`, `REFUSED`).

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `scope.sh` accepts a run B only when every job of B whose name is `check (...)` or `checks-report` is `success` and at least one `check (...)` job exists; the reason is printed. `docs/ci.md` says so. | New cases in `xtask/tests/scope.rs`: B with a red `checks-report` is rejected and the run is `full`; B with all green is `reduced`; B without a `checks-report` job (older runs) is still accepted. `cargo test -p xtask --test scope`. |
| J2 | The `corpus.yml` checker refuses `chmod`, `chown`, `chgrp`, `setfacl` and `install -m` after the proof step in any step of the `replay` job, other than the committed ones (listed in the test); the env-name rule (`PATH`, `NAME`, `ID`, `RUN`) applies to keys outside `env:` only; `corpus --check-report` computes `soak` from the commits and refuses a report whose `soak` differs. `docs/corpus.md` says it. | New cases in `xtask/tests/corpus_workflow.rs` (a workflow with a `chmod` after the proof is refused, the committed one passes, an `env: PATH` key is accepted, a `case` rule on a `PATH` word is still refused) and in `xtask/tests/corpus.rs` (a report with a forged `soak` is refused). `cargo test -p xtask --test corpus_workflow --test corpus`. |
| J3 | The `release.yml` checker refuses `$'` (any ANSI-C quoting), `printf -v`, `${...@P}`, `test -v` and `[ -v`, the numeric operators of `[` (`-eq -ne -lt -le -gt -ge`), `set` other than `set -euo pipefail`, and a `gh release create` whose arguments are not exactly those of the committed workflow. `docs/release.md` says it. | New cases in `xtask/tests/release_workflow.rs`: the bypasses named in NB-0113 N1 (`echo $'a\'b' ; id ; echo $'c\'d'`, `printf -v`, `echo "${x@P}"`, `test -v "a[$x]"`, `[ "$x" -eq 1 ]`, `set -x`), and `gh release create --repo other/repo`, each refused; the committed `release.yml` passes. `cargo test -p xtask --test release_workflow`. |
| J4 | NB-0100 is answered and the notebook reconciled: NB-0100 gets front matter and a dated line with the measured wall time of a full `check` run (cite run ids from `gh api`) and the decision (stay on option A below 5 minutes, revisit above); NB-0103 N5 is marked fixed (MIS-0063), N6 to N9 left open with the reason; NB-0112 N1, N6, N8 and NB-0113 N1, N3 are marked fixed with the test named, the others left as they are; the mission's own leftovers in a new `NB-0116-mis-0063-leftovers.md`. The flow-log row and the INI-0010 Log are added. | `cargo run -p codebase --locked -- check` is green (the gate runs it); each marked point names a test of J1 to J3. |

## Stop when

- A milestone needs a path outside `touches`: set `blocked`, name the path in the Log.
- A line scan cannot refuse a bypass of J3 without refusing a line of the committed `release.yml`: record the construct, refuse it, and change the committed workflow only if the change is one line and keeps its behaviour; otherwise `blocked`.
- Another thread changed `ci.yml` or a checker in a way that conflicts: rebase; if a rule of this contract becomes false, `blocked`.

## Log

- 2026-12-05: contract written by the thread, lint passed (touches, commands, checks before merge, one session of four milestones, one family).
- 2026-12-05: coder: J1 to J4 done on `claude/project-thread-6a0evb`, report in `work/runs/MIS-0063/report.md`. The leftovers note is NB-0117 (NB-0116 was taken on `main`). `review`.
