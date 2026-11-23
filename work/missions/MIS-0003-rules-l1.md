+++
id = "MIS-0003"
title = "Level-1 rules, waivers, severities and exit codes"
initiative = "INI-0001"
status = "ready"
depends_on = ["MIS-0002"]
decided = ["DEC-0007", "DEC-0009", "DEC-0017", "DEC-0039"]
touches = ["crates/codebase-rules/", "crates/codebase-report/", "crates/codebase/", "tests/fixtures/rules/", "tests/expect/", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = ["a pinned copy or commit of Forgeron and the findings its own scripts report on it (needed by J2 only)"]
+++

## Objective

`codebase check` evaluates every level-1 primitive of `design/03` §3.2 over the workspace model, with severities, expiring waivers and the exit codes of `design/03` §6, and prints findings in the error standard. Every rule has a self-test.

## Why

The certify loop is the product's core and the first thing the owners use. Rules are pure functions of the model, so they can be tested without a repository on disk.

## Constraints

- A rule is a pure function of the model (and of file contents read through `FileSource`): no network, no environment, no clock except an injected `now`.
- Primitives: `requires`, `forbids`, `require_mention`, `file_contains`, `file_matches`, `json_path`, `toml_path`, `deps.rule` (allow, deny, allow_only), `versions.exact`, `licence` per path, `toolchain.pinned`, `commit-msg` (Conventional Commits, built in), `codeowners.covers`. Behaviour as in `design/03` §3.2.
- Severities `error`, `warning`, `info`; exit codes 0 conform, 1 non-conform, 2 contract invalid, 3 internal error, 4 environment problem (`design/03` §6). `--strict` makes warnings fail.
- A rule marked `locked` cannot be waived or downgraded by a repository (DEC-0016). Waivers follow DEC-0017; an expired or unused waiver is reported.
- A new rule can carry `becomes_error = <date>`: warning before the date, error after (update fatigue, `design/04` §6).
- Findings carry rule id, severity, project, path, line, a `fix` text written for an agent as much as a human (a command or a precise edit, never "consider"), and a docs anchor. `--format text|json` here; SARIF and GitHub annotations come with MIS-0004.
- `codebase check --staged` evaluates only the staged files and must stay under one second on a mid-size repo.
- `codebase rules test` runs each rule against its `pass` and `fail` fixtures (`design/03` §9). A rule without both fixtures fails the self-test.

## Out of scope

Level 2 (MIS-0005), delegate rules (MIS-0004), autofix beyond "create the file from the layer" (MIS-0006).

## Context

`design/03` §3, §6, §7, §9, §10; `design/02` §3.10; `design/10` §4, §5.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | every primitive has pass and fail fixtures and the self-test is green | `cargo nextest run -p codebase-rules` and `cargo run -p codebase -- rules test tests/fixtures/rules/` exit 0, and a test proves the self-test fails when a rule's fail fixture is removed |
| J2 | on the pinned Forgeron copy the findings equal the expected set exactly, no more and no fewer | `cargo nextest run -p codebase --test forgeron_parity` against `tests/expect/forgeron/` (blocked on the owner's pin; J1 and J3 do not wait for it) |
| J3 | severities, waivers and exit codes behave as specified | `cargo nextest run -p codebase --test check_cli`: exit 0, 1, 2, 3, 4 each reproduced; expired waiver reported; locked rule cannot be waived; `--strict` and `becomes_error` covered |

## Stop when

A rule needs I/O beyond the model. Parity needs a code-level import graph (then it is a delegate rule, MIS-0004). The owner's Forgeron pin is not available: finish J1 and J3, set J2 `blocked`.

## Log

(empty)
