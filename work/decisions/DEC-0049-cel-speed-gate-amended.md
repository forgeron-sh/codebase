+++
id = "DEC-0049"
title = "Level-2 rules: keep CEL, amend the TC-01 speed gate"
kind = "tech"
status = "accepted"
supersedes = []
affects = ["MIS-0005"]
+++

## Question

TC-01 (MIS-0005) failed its speed gate for `cel` and `regorus`: 1,000 rules over 100 projects in under 50 ms. What now?

## Options

a. Keep CEL and replace the gate by one the measurements support.
b. Keep the gate and drop level 2 from v0.
c. Add primitives to level 1 and drop level 2.

## Decision

Option a, chosen by the owner on 2026-11-23 ("Option a go") after the report that recommended it.

- Engine: `cel` 0.16.0 pinned exactly, `default-features = false, features = ["regex"]`. `regorus` is out.
- The gate "1,000 rules over 100 projects under 50 ms" was a hypothesis written before any measurement, not a product requirement. It is replaced by:
  - 100,000 evaluations of trivial rules under 150 ms on one thread;
  - the ten hard rules of the spike, each on the projects its selector picks, under 150 ms on one thread;
  - the result cache by `(rule hash, model slice hash)` of `design/03` section 10 makes an unchanged rule free on the second run.
- `ws.projects` and `ws.edges` are bound as variables, never as functions that copy.
- Evaluation budget: 200,000 comprehension iterations, plus a wall-clock deadline; exceeding either is a finding, not a crash.
- Points the mission settles and logs: whether `manifest`, `project.deps`, `project.licence`, `project.owners` join the model (zero-copy, bound before evaluation) or stay `ws.read_*`; a position for runtime errors.

## Consequences

MIS-0005 goes back to `ready` and re-runs from J1 with the amended gate. J1 to J3 are unchanged except that J1 records this decision instead of updating DEC-0010, which stays as it is.

## Measured (MIS-0005)

Recorded by MIS-0005 J1, the decision itself is unchanged. Engine: `cel` 0.16.0, `default-features = false, features = ["regex"]`, pinned `=0.16.0` in the workspace `Cargo.toml`. Release build, Linux x86_64, 4 cores shared, one thread, the whole `evaluate` call over 100 projects, 300 edges and 1,200 files (`crates/codebase-rules/tests/cel_speed.rs`, run with `--ignored`):

- 100,000 trivial evaluations (1,000 rules): 67 to 140 ms, median 89 ms (18 runs). The gate (150 ms) is met.
- The ten hard rules, each on the projects its selector picks: 113 to 285 ms, median 148 ms (18 runs). The gate (150 ms) is met at the median, not with a margin; rule 10 alone is 85 to 110 ms, at the interpreter's floor of about 1 microsecond per comprehension iteration. Details in the Log of MIS-0005.

