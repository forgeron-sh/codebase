# MIS-0053 report (coder, full lane, condensed by the orchestrator)

Commits (tests first): 009beaa and 1d411da tests, 8e7c7d0 code, 2f3d61b fixes, 059746b Log. Mission status set to `review`.

## Built
- `rust` 1.3.0: `check` = `codebase:check`, `fmt`, `clippy`, `test` as strings plus a gate `checks` (table, `targets = []`, needs the four); `clippy` and `test` no longer declare `outputs`; changelog.
- `base` 1.2.0: when `rust_toolchain is defined`, `check.yml` has `permissions: contents: read, checks: write` and runs `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github` after `codebase check --strict`; `GITHUB_TOKEN` only in that step; no `--cache`; without `rust` the file is byte-identical to 1.1.0.
- Shop change set moved to base 1.3.0 (`tests/fixtures/update/shop-v2/`), `examples/` regenerated, `codebase.lock` regenerated.
- Codebase itself: `[workflows.check]` (`codebase:check`, `suite`, gate `checks`); its own task `check` renamed `suite` (a workflow and a task cannot share a name).
- CI: new job `checks-report` in `ci.yml` (needs `scope`, skipped when reduced, builds `codebase`, runs the fixture `tests/fixtures/run/checks-report/` with `--plain --report-md --checks github`; on a same-repo PR fails on CBK-0548 to 0551; fork PR passes; `checks: write` only in that job).
- Docs: `docs/run.md`, `docs/ci.md`, `docs/update.md`.

## Deviations
1. The mission's `gate` job read as `check`: `checks-report` is a separate job so `checks: write` never sits in the test job. It adds a cargo build to PR CI (about 3 min target unmeasured).
2. An owner who changed `steps` gets a conflict (three-way merge as documented), not `kept`; an owner's `outputs` on `clippy` is `kept`.
3. J1 overlap shown by the sum of task durations over wall clock and by the plan having no `needs` among the four.
4. J3 test is a new file `check_workflow.rs`.
5. Strings-only workflows are not reported as checks (said in changelogs and docs).
6. Old-layer fixtures are overlays.

## Tests changed after their commit (none weakened)
`base_layer_update` tags v1.1.0/v1.2.0 (CBK-0407); `rust_layer_update` assertion `!contains("conflict  ")`; `check_workflow` golden comment wording; `tests/golden/update/shop/GUIDE.md` versions and three context lines; `tests/expect/shop/expired-waiver.json` line 219 to 226; `rust_layer_tasks` type alias.

## Gate (coder, own target dir)
fmt, clippy, shop --check, codebase check, deny, lint-selftest ok. nextest: all pass except 10 tests needing gitleaks or dependency-cruiser (missing in the session; `delegate_depcruise` pass alone). `--delegates` not run (gitleaks missing).

## Not checked
J5 on a real pull request (job green, check runs listed, revert of `checks: write`): to watch on the PR.
