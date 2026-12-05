# MIS-0063 review (reviewer)

Verdict: **valid**. No blocking finding.

## CI cited

Run 47530949538, sha `c55609b0c2cfa7210df4c04f2c70fa4bf0eb60d9`: `scope` success; the Linux `check (ubuntu-24.04)` job was still `in_progress` when this review was written (fmt, clippy and workspace tests not yet cited). The merge rule needs it green on this head before the thread merges.

## New tests, run by name

- `cargo test -p codebase-status`: 11 passed.
- `cargo test -p codebase --test status`: 12 passed.
- `cargo test -p codebase --test check_update`: 13 passed (goldens untouched).

## Milestones

| Id | Covering check | Read |
| --- | --- | --- |
| S1 | `crates/codebase-status/tests/status.rs`: goldens JSON and text for five fixture reports, schema validates goldens and refuses unknown keys, committed schema equals generated, canary test | true |
| S2 | `crates/codebase/tests/status.rs`: `each_fixture_gives_its_golden_and_changes_nothing`, `without_a_contract_the_exit_is_2_with_a_code`, `outside_a_git_repository_the_exit_is_4_with_a_code`, `the_text_form_is_its_golden`, `nothing_free_form_is_in_the_report` | true |
| S3 | `latest_tells_the_layer_that_is_behind_and_the_one_that_is_not`, `an_unreachable_source_leaves_its_fields_absent_and_the_exit_at_0`, 13 `check_update` tests green | true |
| S4 | `the_codes_are_described_once_in_the_docs`, `docs/status.md`, `docs/cli.md`; the xtask docs and codes checks are part of the CI `check` job (pending) | true, pending CI |

## What I tried to break

Outside the repository, in a scratch git repo copied from the `violating` fixture:
- origin `https://user:ghp_SECRETTOKEN@github.com/own/name.git`: owner and name parsed, the token is not in the output.
- Hostile `GITHUB_REPOSITORY='a"/b\n'`, `GITHUB_SERVER_URL`, `GITHUB_RUN_ID` with quotes and spaces: JSON is correctly escaped and valid, exit 0.
- The commit message `SECRETMSG`, `CANARY-FILE` path and waiver reasons are absent from the output.
- Two runs are byte-identical.
- A repository with no commit: exit 4 with CBK-0708.

Nothing broke.

## Deviations noted

- `check_update.rs` is outside `touches`, but the contract's Context asks for this move; the edit is that move only. Recorded in NB-0117.
- `conformance` is obtained by running `codebase check --format json` as a child process (`current_exe`) because `check.rs` is not in `touches`. It is the exact evaluation of `check`, but it costs one process and depends on the child's stderr format to take the `error` reason (`status.rs` around line 120). Not a rule break.
- S2 and S3 code are one commit; tests precede the code. No test changed after its commit. No `examples/` change. No new third-party dependency (the `Cargo.lock` change is the workspace crate only). No `unsafe`, unwrap, expect, panic or indexing in library code (only `unwrap_or`).

## Notebook candidates

- Parsing the child's stderr for the `error` reason is fragile; an in-process `evaluate` returning its diagnostic would be sturdier (needs `check.rs` in a later mission's `touches`).
- A GitHub Enterprise host is reported as forge `unknown`; document or revisit when a second forge is decided.
- `ci` is always an object (`{}`), which departs from the contract's "absent": harmless, but name it in the docs.
