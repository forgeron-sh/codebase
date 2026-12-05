# MIS-0042: report of the coder (condensed by the orchestrator)

Built: `codebase run --observe` and `--observe-report`, new crate `codebase-observe`, `codebase_vcs::list_paths`, the `check` task in Codebase's own `codebase.toml`, `.github/workflows/observe.yml`, `docs/observe.md`, schema `schema/codebase-observe-1.json`. 12 commits, Linux only (macOS and Windows off by owner decision).

- S1 passed: `codebase run check` under the strict environment (1,245 tests, one time-bound miss under load).
- J1 (17 tests), J2 (observe_cli 11, observe_links 3, listing 3), J3 (100,008 entries, debug 0.66 s / 46 MiB, bounds 20 s / 128 MiB; SIGINT gives 130 within 2 s), J4 (observe_workflow 5): pass.
- Final run on Linux: fmt and clippy clean; nextest 1,286 run, 6 failed only because dependency-cruiser is not installed locally (ci.yml installs it); shop --check clean; `codebase check` and `--strict --delegates` exit 0.
- One test fixed after its commit (9e0a76b, clippy refused JSON indexing in helpers).

Decisions where the contract left room: cargo-deny 0.21.0 installed in observe.yml (the check task's tests include xtask::j2::cargo_deny_check_passes, which fails when the tool is missing); gitleaks and depcruise not installed there (tests skip); same concurrency group as ci.yml; timeout 120 min; test-only limit env vars documented; no error code used (CBK-0580..0599 reserved).

Not verified: macOS and Windows; observe.yml never ran (J4 artefact line open until a PR run); possibly flaky `codebase-fetch` test `deep_paths_stay_within_the_bound_of_the_path_table` (62.7 s once under load); existing warning for unused `rest` in `crates/codebase/src/tool_common.rs:418`, outside touches.

Two J4 commit messages lack the "MIS-0042 J4," prefix.

## Added after the review (fix round 1, by the orchestrator)

Tests changed after their commit, besides 9e0a76b:
- `crates/codebase-observe/tests/observe.rs:445`, in `ac47a7e`: the runtime assert on the 96-byte entry size became a compile-time assert (stronger).
- `crates/codebase/tests/observe_cli.rs:208`, in `7a039a2`: the "not a git work tree" fixture went from `core.bare` to a `GIT_WORK_TREE` pointing at a missing directory; assertions unchanged. A directory with no `.git` exits 4 before observe starts, with and without `--observe`.

Pinned action SHAs checked with `git ls-remote`: `actions/checkout` v4.2.2 = 11bd71901bbe5b1630ceea73d27597364c9af683, `actions/upload-artifact` v4.6.2 = ea165f8d65b6e75b540449e92b4886f43607fa02.

J4 workflow proof: `observe` run 47093571225 on 8c93dbc succeeded (Linux); artefact `observe-report` (id 15712062487): `report.json` valid against `schema/codebase-observe-1.json` (status complete, 0 writes outside outputs, 2,064 entries, peak 29.8 MiB), `summary.txt` shows `.#check` ok in 118.4 s. macOS and Windows never ran, by the owner's decision of 2026-12-03.
