# MIS-0068 review

Verdict: valid. No blocking finding.

## CI cited

Full `ci` run on 555cc57c4dd6702439d8177020d95bd79df8a267, https://github.com/forgeron-sh/codebase/actions/runs/47539645136: `check (ubuntu-24.04)` success, `action` success, `action-remote` success, `checks-report` success, `scope` success. The tag `v0.2.0` resolves to 2de981a5 (`git ls-remote`), the commit `action-remote` pins.

## New tests, run by name

- `cargo test -p codebase --test status`: 12 passed.
- `cargo test -p codebase-run --lib`: 8 passed (`a_step_blocked_through_skipped_steps_names_the_failure_behind_it`).
- `cargo test -p xtask --test action`: 25 passed. `--test release_workflow`: 20 passed.

## Milestones

| Line | Covering check | Verdict |
| --- | --- | --- |
| L1 | `status.rs` goldens (`each_fixture_gives_its_golden_and_changes_nothing`, line 143 asserts empty stderr; `invalid` golden holds the `error` reason); `root_step` unit test | true |
| L2 | `a_malformed_sha256_input_is_refused_before_any_download`; the `run` input and the `install.outcome` guard are read in `action.yml`, not tested by name (the report says so) | true, partly unautomated |
| L3 | `the_remote_action_job_uses_the_released_action_by_its_tag_commit`; job `action-remote` green | true |
| L4 | `NB_0113_BYPASSES` (eight new cases) in `release_workflow.rs` | true |

## What I tried to break

Invariant: `codebase status` in process leaks nothing to stderr, leaves the capture clean, keeps the one-line reason.

- Scratch git repository from `tests/fixtures/status/invalid`, `codebase status --json` with: unknown key, unclosed `[[`, three unknown keys (several diagnostics), `schema = 2`, and the original again. Every run: exit 0, stderr 0 bytes, `conformance.status = "error"`, and `error` equal to the first line of `codebase check`'s diagnostic with the `error[CBK-nnnn]: ` prefix removed (for several diagnostics, the first one, as before).
- Capture state: `captured` is called once, in `status.rs:156`; it stores `Some(vec)`, runs, and `take()`s it, so the slot is `None` on return whatever the result (an `Err` is an ordinary return). Only a panic inside `evaluate` would leave it set; the binary does not catch panics, so it ends there. Not breakable here.
- `evaluate` and what it calls (`clock`, `run_rules`, `fail`) all go through `say`. `eprintln!` remains in `check.rs:243,286` (commit message, SARIF notes) and `extends.rs:233,303`, but none is reached by `evaluate` with `Format::Json`, `staged: false`, `delegates: false`.
- Action snippets, extracted and run in bash: sha256 `abc`, 64 upper-case hex, 64 hex followed by a newline are refused (a 64 lower-case hex and the empty value pass); this step runs before any download. `run` of `check` and `check fmt` pass; `""`, `"   "`, two lines are refused. See N1 for a trailing newline.

## Findings

No blocking finding. The AGENTS.md rules hold in the diff: no `unsafe`, no `unwrap`/`expect`/`panic`/indexing in library code (`steps.get`, `.first`-style access, `get(at + 3..)`), no new dependency, no decision or contract edited, every touched file is in `touches` (`work/missions/MIS-0068-...` and `work/runs/` are the mission's own).

## Notebook candidates

- N1. `action.yml:141`: a `run` value with a trailing newline is refused. A YAML block scalar (`run: |` with one line) gives `check\n`, and the rule `*$'\n'*` rejects it as "two lines". The contract says one line, and the docs use the inline form, so this is not false, but the message is misleading for that case. Consider trimming one trailing newline, or saying so in `docs/ci.md`.
- N2. The `run` input check (newline, empty) and the `install.outcome == 'success'` guard of the save step have no automated test; only the sha256 check has. A test that runs the extracted step with the inputs of N1 and the empty cases would make L2 fully checked.
- N3. Tests were not committed before the code: the sha256 test sits in a06f685 with the Action change, and the `root_step` test in 8a88e22 with the fix. The report does not name this; it is not a changed assertion.
- N4. `workspace::captured` is not panic safe and does not nest (an inner call would reset the outer buffer). Fine for the one caller; a doc line on that would help the next one.
- N5. `status.rs` golden coverage of the error reason has one diagnostic case (`invalid`); the several-diagnostics case is only verified by hand here.
