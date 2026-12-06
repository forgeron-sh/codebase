# MIS-0120 review (reviewer)

**Verdict: valid.** No blocking finding.

CI: the Linux `check (ubuntu-24.04)` job on sha 2addfb8 was still `in_progress` when this was written; the other jobs of that run (`check / checks`, per-project, fan-a/b/c, action, action-remote) are green. Cite the final result before merging.

## Tests run (by name, `CARGO_TARGET_DIR=/home/claude/target-review`)

`cargo test -p codebase-contract`, `cargo test -p codebase-plan`, `cargo test -p codebase --test plan_cli`: all pass (plan_cli 25 passed).

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| R1 | contract `tests/parse.rs` (12 `invalid/ready-when-*` fixtures, valid `ready-when.toml`), `merge.rs`, `json_schema.rs` | yes |
| R2 | plan `tests/resolve.rs` (fields, provenance, absent when unstated, project override replaces whole), `resolve-overrides.json` is the only plan golden changed | yes |
| R3 | plan `tests/graph.rs` (failing and passing case per (a) to (e), selector, unselected task) and `plan_cli` (exit codes, every code documented once) | yes |
| R4 | `plan_cli` docs test; `cache_run` per the report; `key_vs_affected.rs` changed by one line | yes |

## What I tried to break

Existing contracts and goldens: the only plan golden changed is `resolve-overrides.json` (declared in `touches`); the fixture `plan/resolve/codebase.toml` moved from `persistent = false` plus a string `ready_when` to a valid table (necessary, since CBK-0660 now refuses the old one). The string form failing to parse is the specified behaviour. No cache golden changed. Files touched are all inside `touches`; mission files changed only in status and log; no dependency added by this mission.

## Notebook candidates

- The R3 tests commit (532e43b) declares the codes so it compiles, so "tests before code" holds only loosely. Acceptable.
- `plan_cli` "every code follows the last" test was relaxed to allow the 660 range gap. This is named in the report, by design, but the new test no longer catches an accidental gap elsewhere.
- Layer merge of two `[tasks.x]` texts goes by key for `ready_when` (a port from one layer and a log from another are both kept), not replaced whole as the contract's wording "replaced as a whole" suggests. The report flags it. The owner should confirm; MIS-0122 may find a table with two probes surprising.
- DEC-0080 point 6 (one interactive task per run) is left to MIS-0123 (free codes CBK-0665 to 0669).
