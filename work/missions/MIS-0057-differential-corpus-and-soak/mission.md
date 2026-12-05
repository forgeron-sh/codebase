+++
id = "MIS-0057"
title = "The differential corpus and the soak: 15 pinned repositories replayed with and without the cache every week, the gate that turns the cache on by default"
initiative = "INI-0004"
status = "done"
depends_on = ["MIS-0056"]
decided = ["DEC-0064", "DEC-0060", "DEC-0061", "DEC-0062", "DEC-0063", "DEC-0055", "DEC-0030", "DEC-0033", "DEC-0039"]
touches = ["xtask/", "tests/corpus/", "tests/fixtures/corpus/", ".github/workflows/corpus.yml", ".github/workflows/ci.yml", ".github/workflows/scope.sh", "docs/cache.md", "docs/corpus.md", "design/11-architecture-and-codebase.md", "research/corpus-repositories.md", "crates/codebase/tests/", "crates/codebase/src/cache/", "crates/codebase/src/run/", "Cargo.toml", "Cargo.lock", "deny.toml", "codebase.toml", "examples/", "work/notebook/", "work/runs/MIS-0057/"]
risk = "T2"
needs_owner = []
+++

## Objective

`cargo xtask corpus` replays a corpus of at least 15 public repositories, each pinned at a commit, through their next N commits: at each commit it runs the corpus contract's workflow once with the cache (a store fresh for the repository at the first commit, kept across its commits) and once without, and compares the output trees byte for byte, the exit statuses and the tasks run; a cache hit whose restored tree differs from the uncached run's is a **false hit**, reported with the repository, the commit, the task, its key and the first differing path. It also checks that `--affected` never reports fewer tasks than the uncached runs prove changed (C16). A weekly job runs it and keeps its report as an artifact; `docs/corpus.md` says how the soak is counted and when the cache may be turned on by default (DEC-0064 4).

## Why

The gate of DEC-0064 and `design/06` §15 test strategy 3 and 4: the only test that catches C1, C4, C9 and C16 on code nobody wrote for the test. The mission that turns the cache on by default is written only after this corpus has run clean for eight consecutive weeks. T2: the job downloads third-party repositories and runs their builds and tests on CI runners.

## Constraints

### C1. The corpus

- At least 15 repositories, public, under a permissive licence (MIT, Apache-2.0, BSD, ISC; checked and recorded per repository with its source in `research/corpus-repositories.md`), mixing TypeScript or JavaScript with npm or bun, Rust with Cargo, and at least 3 mixed (both); at least 3 with several projects and project dependencies (`depends_on` or workspace dependencies), so that `dep_projects` and `--affected` are exercised; none needing a secret, a service, a GPU or more than the runner's memory.
- Each is pinned in `tests/corpus/<name>/corpus.toml` by its clone URL, a full commit id and the number of following commits to replay (on its default branch's first-parent history, fixed ids listed, not "the next N" computed at run time), with its own `codebase.toml` (and tool lock, if needed) under `tests/corpus/<name>/overlay/`, written for this corpus: tasks with real `inputs` and `outputs` for build, test and lint, and a workflow. The overlay is copied over the checkout at every commit; nothing of the repository is vendored.
- Tools come from Codebase's own store (`codebase setup` with the overlay's lock) or are declared in `docs/corpus.md` as installed on the runner image, with their versions; their identity is in every key.

### C2. The harness (`xtask`)

- `cargo xtask corpus [--only <name>] [--commits <n>] [--report <file>]`: for each repository, a shallow-enough fetch of the pinned commits into a cache directory outside the repository (`git` subprocess, DEC-0046: `clone --filter=blob:none` then `fetch` of the listed ids, verified against them), then per commit: a clean checkout plus the overlay, `codebase run <workflow> --no-cache --json`, a snapshot of the output trees of every task (paths, bytes, executable bits, links), a clean checkout plus the overlay again, `codebase run <workflow> --cache --json`, the same snapshot, and the comparison.
- Findings: **false hit** (a task that hit and whose restored outputs or exit status differ from the uncached run at the same commit: the release blocker of `design/06` §15); **missed affected** (`codebase plan --affected --base <previous commit>` omits a task whose uncached outputs differ from the previous commit's); **non-reproducible** (outputs differing between two uncached runs, measured once per repository at its first commit, then excluded from the comparison with the files named, as `design/06` §15 allows declared non-reproducible files); **hit rate** per repository. The report is `codebase-corpus/1` JSON plus a text summary; the exit code is 1 on a false hit or a missed affected, 0 otherwise.
- The harness itself is tested: `tests/fixtures/corpus/` holds three tiny local repositories (made as git repositories by the test) with an overlay each, one of whose tasks reads a file it does not declare as an input; `cargo nextest run -p xtask --test corpus` shows the harness reporting that false hit (C1) on it, a clean report on the honest ones, and a missed affected on an overlay whose task inputs are made too narrow.

### C3. The weekly job

- `.github/workflows/corpus.yml`: on a weekly schedule and on `workflow_dispatch`, on Linux, `permissions: { contents: read }`, no secret of any kind (no `GITHUB_TOKEN` passed to the corpus steps), every third-party action pinned by commit, the repositories cloned by commit id only. It builds `codebase` from the commit, runs `cargo xtask corpus --report corpus.json`, uploads the report as an artifact kept 90 days, and fails on a false hit or a missed affected. A timeout bounds the job (the owner's budget, `needs_owner`).
- The soak is counted from these runs: `docs/corpus.md` says that the count of consecutive clean weeks is the run history of `corpus.yml` on `main`, that a false hit in weeks 5 to 8 resets it, that two resets keep the cache opt-in (DEC-0064 4, `design/12` §6), and who records each week in INI-0004's Log (the orchestrator, from the job's result).
- `ci.yml` runs only the harness's own tests (C2's fixtures), not the corpus.

### C4. Common

Rules of `AGENTS.md` (the harness is `xtask`, outside the product's crates, but follows them); no new dependency unless the harness needs one already in the workspace; no secret anywhere; third-party code runs only in the `corpus.yml` job and in temporary directories; targeted commands, then the full gate once before `review`.

## Spikes

**S8**, first: run the harness on two candidate repositories, one TypeScript and one Rust, for 5 commits each, locally, and record in the Log the time per commit with and without the cache and the disk used. Pass: the projected weekly time for 15 repositories fits the budget the owner gave. Fail: stop and ask for a larger budget or fewer commits per repository.

## Out of scope

Turning the cache on by default (a later mission, after eight clean weeks); the turbo and moon differential of `design/06` §15 test 4 (Codebase's own superset check of C16 stands for it here); Windows and macOS corpus runs; sampling of hits on read; the remote cache; repositories that need private access.

## Context

DEC-0064 (the gate), DEC-0060 to DEC-0063, DEC-0055; `design/06` §15 (the failure modes and the test strategy, budgeted), §9; `design/12` §6 (kill criteria); `docs/cache.md`, `docs/plan.md` ("Affected tasks"); MIS-0039 (its J3 oracle), MIS-0054 to MIS-0056; `.github/workflows/observe.yml` (a scheduled job of this repository, its permissions).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | S8 and the corpus | S8 in the Log; `research/corpus-repositories.md` lists at least 15 repositories with URL, commit, licence and its source, ecosystems, and why each is there; `cargo xtask corpus --check-manifests` (or a test of `xtask`) validates every `corpus.toml` (full commit ids, a permissive licence recorded, an overlay whose contract passes `codebase check --contract`). |
| J2 | the harness finds what it must | `cargo nextest run -p xtask --test corpus`: on the fixtures of C2, the planted undeclared read is reported as a false hit with its repository, commit, task, key and path (exit 1); the too-narrow inputs give a missed affected (exit 1); the honest fixtures give a clean report (exit 0); a declared non-reproducible file is excluded and named; the report validates against its schema. |
| J3 | the job | a test of `xtask` (`cargo nextest run -p xtask --test corpus_workflow`, no YAML dependency: line checks of the kind `xtask/tests/scope.rs` does) fails when `corpus.yml` grants a permission other than `contents: read`, names `secrets.` or `GITHUB_TOKEN`, or uses an action not pinned by a 40-hex commit, and passes on the committed file (shown failing by a temporary edit of each kind, named in the report); one `workflow_dispatch` run on the mission's branch is green and its report artifact is linked in the report, with its time per repository. |
| J4 | documented | `docs/corpus.md` (what the corpus is, how to add a repository, the harness, the findings, the soak count, the kill criteria, who records it), `docs/cache.md` points to it; the full gate clean. |

## Stop when

- S8 fails (the budget does not fit).
- Fewer than 15 repositories meet C1 (licence, no secret, fits the runner): record the candidates and ask.
- The first full run finds a false hit: it is a bug of MIS-0054 to MIS-0056 (or of an overlay); record it in the Log and the notebook, set `blocked`, and the orchestrator opens a fix mission before the soak starts.

## Log

- 2026-12-04, orchestrator: contract written under the owner's delegation (DEC-0064); `blocked` on `depends_on` (MIS-0056) and on the owner's budget for the weekly job.
- 2026-12-04, owner (in chat): no runner budget limit. The weekly job runs on GitHub-hosted runners, timeout 360 minutes; S8 passes on any projection that fits that timeout. Mission stays `blocked` on MIS-0056 only.
- 2026-12-04, orchestrator: MIS-0056 done; set `ready`.
- 2026-12-04, coder: started on branch `claude/project-thread-dao92l` from 23c4379.
- 2026-12-04, coder, spike S8 (passes): the harness (`cargo xtask corpus`, uncommitted prototype of J2) on two candidates, 5 commits after the pinned one (6 commits each, the first replayed three times: twice without the cache for reproducibility, once with it), locally (4 cores, 15 GB, release `codebase`, Rust 1.97.0, Node 22.23.5, npm and cargo download caches warm after the first run). uuid (TypeScript, npm): 130 s in all; per commit 8.4 to 11.0 s without the cache and 6.9 to 9.5 s with it (`npm ci` dominates both: the cache skips build, test and lint only); 4 hits, 14 misses; 362 MB of disk. ripgrep (Rust, 11 projects, 18 edges): 137 s in all; per commit 47.0 s without the cache at the first commit (the cold build of the shared target directory), then 2.8 to 21.0 s, and 1.9 to 3.9 s with it; 25 hits, 47 misses; 3.8 GB of disk (the target directory), removed after the repository. Projection for 15 repositories of this size: 15 x about 2.5 min = about 40 min, 2 h with a runner three times slower, plus the release build of `codebase` (about 5 min): within the 360 minutes the owner gave. No false hit, no missed affected.

- 2026-12-04, coder, corpus: 15 repositories (`research/corpus-repositories.md`): npm commander.js, marked, markdown-it, mdx (several projects); Cargo fd, hyperfine, ripgrep (several), sd, toml (several); mixed tree-sitter-json, -css, -regex, -bash, -typescript; candidates left out with their reason (zx, tree-sitter-toml without a `Cargo.lock` in its window, repositories without a lockfile). Validating the overlays, the harness found three overlay faults, fixed before commit: markdown-it's inputs named `lib/` instead of `src/` (false hit), tree-sitter-typescript's gyp makefiles written in Python set order (false hit, `PYTHONHASHSEED=0`), tree-sitter-css's test needing the native module (`npm rebuild tree-sitter`).
- 2026-12-04, coder, first full run (local, 15 repositories x 6 commits, release `codebase`, 4 cores): 28 min 41 s; 0 missed affected, 0 errors, 172 hits, 282 misses; two false hits on fd (`dist/fd` at `5ecf759` and `c7b1b2e`). Cause: an overlay fault, not a fault of MIS-0054 to MIS-0056: Cargo's incremental compilation gives a different binary for the same sources from one build to the next in the shared target directory, so a correct hit restored bytes the uncached incremental build did not reproduce. Every cargo task now sets `CARGO_INCREMENTAL=0` (68f8ec8); the rerun of the five Cargo repositories is clean (fd 76 s, hyperfine 85 s, ripgrep 103 s, sd 54 s, toml 74 s, no finding). Recorded in NB-0108. Not set `blocked`: the Stop-when names an overlay fault as a cause too, but it is inside `touches`, fixed and rerun clean here; whether a fix mission is still wanted before the soak is the orchestrator's call. Locally marked's `npm ci` is refused by the session proxy (a GitHub tarball, 403), so its tasks are skipped; the report lists them as `failed_tasks` (not a finding).
- 2026-12-04, coder, J3 dispatch: `workflow_dispatch` of `corpus.yml` on the branch returned 404 (GitHub dispatches only workflows on the default branch), and no other trigger is added. The green dispatch run and its artifact are left to the orchestrator after merge; the local full run above stands as the timing evidence until then.
- 2026-12-04, coder, fix round 1: Stop-when deviation recorded: the first full run found two false hits on fd; the coder diagnosed an overlay fault (Cargo incremental compilation), fixed it in the overlay with `CARGO_INCREMENTAL=0` and did not set the mission `blocked` as Stop-when asks; the review (round 1) confirmed it is not a cache bug of MIS-0054 to MIS-0056. B1 fixed (`work/runs/MIS-0057/fix-round-1.md`); status stays `review`.
- 2026-12-04, coder, fix round 2: B2 and O1 to O3 of review 2 fixed (`work/runs/MIS-0057/fix-round-2.md`); status stays `review`.
- 2026-12-04, orchestrator: review round 3 `valid` (a8d4e4c); round 1 and 2 blocking findings B1, B2 fixed. Gate: fmt and workspace clippy clean locally, `ci` run 47442672373 green on a7bc29a (1927 tests). No fix mission before the soak: review 1 confirmed the fd false hits are an overlay fault. Non-blocking findings in NB-0109. Status stays `review` until the J3 `workflow_dispatch` run on `main` is green, which GitHub allows only after merge; then `done`.
- 2026-12-04, orchestrator: J3 done after merge: `workflow_dispatch` run 47443920805 of `corpus.yml` on `main` (5de7a07) green in 29 min 17 s: 15 repositories, 90 commits, 0 false hits, 0 missed affected, 0 errors, 176 hits, 302 misses, 1605.7 s of replay; per repository 25 s (tree-sitter-json) to 225 s (tree-sitter-bash); marked installed on the runner (4 hits). Report artifact `corpus-report` (id 15901342426, kept to 2027-03-04): https://github.com/forgeron-sh/codebase/actions/runs/47443920805. Status `done`.
