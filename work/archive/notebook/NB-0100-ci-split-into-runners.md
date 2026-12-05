+++
id = "NB-0100"
title = "Splitting the CI into several runners: proposal and numbers"
status = "fixed"
+++

# NB-0100 Splitting the CI into several runners: proposal and numbers

Measured on this repository (public, GitHub-hosted `ubuntu-24.04`, 4 vCPU), run on head 648579a with a warm dependency cache, and dd192c5 with a cold one.

## Where the time goes

| | cold | warm |
|---|---|---|
| `check` job | 9 min 46 s | 3 min 08 s |
| of which tests (`nextest`, 1500 tests, build included) | most of it | 115 s |
| of which clippy | | 13 s |
| of which fmt | | 2 s |
| fixed cost of any job (set up, checkout 5 s, toolchain 8 s, cache restore 6 s, tools 3 s, Node 6 s) | | about 30 s |
| the two other jobs, `scope` and `gate` | | 11 s and 53 s, in parallel with `check` |

The slow, ignored tests (differential, merge differential, observe on 100 000 files) cost 19 s warm and are now nightly only.

## Options

| | Wall time (warm) | Wall time (cold) | Cost in runners | Complexity |
|---|---|---|---|---|
| A. One runner (now) | about 3 min | about 10 min | 1 | none |
| B. Graph of jobs: `build` (compile once, `cargo nextest archive`), then `fmt`, `clippy` and 3 test partitions (`--partition hash:i/3`) in parallel, then a `gate` that needs all | about 2 min 20 s (30 s start, 20 to 30 s archive transfer, 40 s of tests per partition, then the slowest) | about 9 min: the build is not split, only the tests are | 5 to 6 jobs, each paying about 30 s of fixed cost | a build job that uploads an archive, partition arguments, one required check to name |
| C. Fewer tasks, not more runners: `codebase run check --affected` on the step graph (MIS-0050 to MIS-0053), then the local task cache (MIS-0054 to MIS-0056) | a commit that touches one crate runs only its tests and the tests of the crates that depend on it | same, plus the cache | 1 | the missions already written |

## Limits that matter

- A public repository has 20 concurrent jobs on Linux and 5 on macOS. B uses 6 at most per run, so three pull requests at once fit.
- The cold start of a runner is about 30 s here. A job pays it whatever it does, so a job that does less than about 1 minute of work is a loss.
- The build is the cold cost, and it does not split: one build job, or one cache. Splitting the runners helps the tests, not the first build.

## Recommendation

Stay on A for the pull requests. Take C, which is already planned and is the same idea as the owner's graph of runners, at task level: the step graph decides what must run, the task cache skips what did not change, and the CI becomes a thin shell around `codebase run check`. Move to B only if the warm single job grows past about 5 minutes, because then partitioning the tests pays for its 30 s of overhead per runner. The nightly workflow (`nightly.yml`, `observe.yml`, `tools-real.yml`) already carries what a pull request does not need.

DEC-0065 (2026-12-05) kept option A: one `check` job on one runner, the gate run once in CI.

MIS-0063 (2026-12-05): the threshold above is measured on full `pull_request` runs of `ci.yml`. The wall time of the `check (ubuntu-24.04)` job (`gh api repos/forgeron-sh/codebase/actions/runs/<id>/jobs`, `started_at` to `completed_at`) is 3 min 25 s in run 47527180033, 3 min 36 s in run 47523186960 and 4 min 14 s in run 47529144183. The longest is under 5 minutes, so the decision stays option A: one runner, the gate run once in CI (DEC-0065). Revisit option B when a warm `check` job passes 5 minutes; the status of this note is `fixed` because the question (CI on several runners) is answered, not because option B is built. The owner's graph of runners at task level is option C (INI-0004, INI-0012).
