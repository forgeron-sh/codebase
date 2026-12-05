+++
id = "INI-0012"
title = "Workflows as a graph: steps with `needs`, `matrix` and `when`, reported like the checks of a pull request"
justified_by = ["DEC-0056", "DEC-0057", "DEC-0058", "DEC-0059"]
status = "done"
+++

## Outcome

A workflow of the contract is a graph of steps. `fmt`, `clippy` and the tests run together, and a gate waits for all of them; a step can fan out over projects, platforms or literal values (`matrix`), and run only when a CEL condition holds (`when`), for example only when it is affected. `codebase run check` shows one line per step with its status, live while it runs and final at the end, and the same lines are published on GitHub as the run's step summary and, where the token may, as one check run per step. The definition is the same on a laptop and in CI. Strict environment, `--continue`, `--fail-fast`, `--affected`, `--json`, `--annotate github` and observe mode keep their meaning. A workflow written as a list of strings, as today, runs exactly as today.

## Why

The owner named it on 2026-12-04 as the first axis of the phase after INI-0011. Today `[workflows.check] steps = [...]` is a flat list (MIS-0033): the scheduler runs its tasks as one graph, but nothing orders groups of tasks, nothing names a group's result, and the run ends with one line per task, which in a repository of 30 crates is about 90 lines with no verdict per check. `design/06` §14 sketched `matrix` and `when` and left them out as speculative (`design/12` §3.4); the owner now asks for them. The cache (INI-0004, next) keys the task instances this graph makes (DEC-0056).

## Entry criteria

INI-0003 done for the Codebase side (it is: MIS-0033 to MIS-0036); INI-0010 done (it is). Nothing here touches the cache key, the record or the restore path.

## Exit criteria

1. The `rust` layer's `check` workflow is `codebase:check`, `fmt`, `clippy`, `test` and a gate that needs them, and `codebase run check` on a new Rust repository runs the four in parallel and the gate after them (MIS-0053).
2. A workflow with a `matrix` over projects shows one line per project, a step whose `when` is false is skipped and lets the gate pass, and a platform instance for another system is skipped on this one (MIS-0051).
3. The step report is the same in the terminal, in `--report-md` and in the run JSON, and Codebase's own CI publishes it on a pull request, as a step summary and as check runs (MIS-0052, MIS-0053).
4. Every plan and run golden of a workflow of strings is unchanged byte for byte, on the three systems.

## Effort

About 3 to 4 weeks (estimate): four missions, each a long coder session and a full-lane review.

## Missions

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0050 | step graph: table steps, `needs` between steps, gates, step states in plan, scheduler and run JSON | none | T2 |
| MIS-0051 | `matrix` (project, platform, values) and `when` in CEL, expanded and evaluated at plan time | MIS-0050 | T2 |
| MIS-0052 | the check report: live and final lines, `--report-md`, `steps` in the run JSON, `--checks github` | MIS-0051 | T2 |
| MIS-0053 | the layers and CI use it: `rust` 1.3.0 graph workflow, `base` 1.2.0 `check.yml` publishes the report, Codebase's own CI shows it | MIS-0052 | T2 |

The chain is strict: each mission changes the plan, the scheduler or the run output that the next one builds on, and running two of them at once would merge in `crates/codebase/src/run/` by hand.

## MIS-0045

MIS-0045 (a contract any machine can replay, and the install step of the generated CI) is **not absorbed** (DEC-0056): it stays in INI-0011, unchanged and `ready`, with its owner input on where the binary is distributed from. INI-0012 does not depend on it. MIS-0053 and MIS-0045 both change `layers/base/files/.github/workflows/check.yml.j2`, on different lines; the one that merges second rebases and regenerates the examples. For the orchestrator: if the owner settles MIS-0045's input before MIS-0053 starts, run MIS-0045 first, so that MIS-0053 can also check the generated workflow on a real runner.

## Out of scope

Nested workflows, conditions on another step's outcome, `continue-on-error`, outputs between steps, approval steps, secrets, `include` and `exclude` in a matrix, task logs in a check run, check runs created live per step, a second forge, the cache (INI-0004), sharding (INI-0006).

## Log

- 2026-12-04, orchestrator: created under the owner's delegation, with DEC-0056 to DEC-0059 accepted and MIS-0050 to MIS-0053 written; MIS-0050 `ready`.
- 2026-12-05, orchestrator: MIS-0050 to MIS-0053 done; exit criteria 1 to 3 met by those missions, 4 by their byte-identity checks on strings workflows. Set `done`. Leftovers in NB-0099, NB-0101 to NB-0103.
- 2026-12-05, orchestrator: MIS-0060 written at the owner's request to clear the open workflow notes (NB-0051 to NB-0057 where open, NB-0099 to NB-0103); the initiative stays `done`, its exit criteria are unchanged.
- 2026-12-05, coder of MIS-0064: the CEL parse runs on a thread of known stack, prefix operators and ternaries count in the depth, a blocked step names the failure behind it, the report is escaped and in the plan's order, the live block counts columns and rows, the tracker is linear; NB-0101, NB-0102, NB-0114 marked, NB-0118 holds the leftovers. Status `review`.
