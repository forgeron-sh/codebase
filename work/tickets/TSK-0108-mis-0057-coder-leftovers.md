+++
id = "TSK-0108"
title = "MIS-0057 coder leftovers"
status = "triage"
priority = ""
source = "NB-0108 (archive/notebook/NB-0108-mis-0057-coder-leftovers.md)"
closed_by = ""
+++

Findings of the MIS-0057 coder while validating the corpus overlays and running the full corpus locally (`work/runs/MIS-0057/report.md`).

- N1: the first full local run (15 repositories, 6 commits each) reported two false hits on fd (`dist/fd`, commits `5ecf759` and `c7b1b2e`, build key `e7f1614a…`). Cause: Cargo's incremental compilation is not byte-reproducible across builds in a shared `CARGO_TARGET_DIR`, so a restored binary from an earlier commit with the same inputs differs from a fresh incremental build. It is an overlay fault, not a cache fault: every cargo script in `tests/corpus/*/overlay/codebase.toml` now sets `CARGO_INCREMENTAL=0`, and the rerun of the five cargo repositories is clean. The harness's reproducibility measurement (two uncached runs at the first commit) did not catch it, because both runs build from the same incremental state; only a later commit shows it. A third uncached run after a first change, or a `CARGO_INCREMENTAL=0` check in `--check-manifests`, would catch the next one.
- N2: node-gyp writes `build/*.target.mk` in Python set order, which depends on `PYTHONHASHSEED`; tree-sitter-typescript gave a false hit on it until its binding task set `PYTHONHASHSEED=0`. Any future overlay that runs node-gyp needs the same.
- N3: markdown-it's overlay first declared `lib/**` as the build inputs; the sources are under `src/`. The harness reported it as a false hit during validation, which is the harness working; the overlay was fixed before commit.
- N4: marked's `npm ci` fetches `https://github.com/markedjs/marked/tarball/v18.2.0` (a dev dependency pinned to a GitHub tarball); the session proxy refused it (403), so locally every marked task after the install was skipped. The report now lists such tasks under `failed_tasks` (not a finding). It should install on GitHub-hosted runners; if the weekly job shows marked with all tasks failed, replace it with a candidate from `research/corpus-repositories.md`.
- N5: `workflow_dispatch` of `corpus.yml` from the mission branch returned 404: GitHub dispatches only workflows present on the default branch. J3's green dispatch run can only be made after merge; the orchestrator runs it and links its artifact.
- N6: sd is a single package at its pinned commit and splits into `sd/` and `sd-cli/` later in its replay window, so it is declared `several_projects = false` and its overlay builds and tests at the workspace root. A repository whose layout changes inside the window keeps its start-time overlay.
- N7: `several_projects` is self-declared in `corpus.toml` and checked only at the first commit (by the edge count from `codebase workspace --json`); a repository that loses its edges later still counts toward the three required.
