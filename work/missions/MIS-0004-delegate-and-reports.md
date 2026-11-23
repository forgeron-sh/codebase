+++
id = "MIS-0004"
title = "Delegate rules and report formats"
initiative = "INI-0001"
status = "running"
depends_on = ["MIS-0003"]
decided = ["DEC-0009", "DEC-0012", "DEC-0033"]
touches = ["crates/codebase-rules/", "crates/codebase-report/", "crates/codebase/", "tests/fixtures/delegate/", "tests/expect/"]
risk = "T1"
needs_owner = []
+++

## Objective

A rule can delegate to an external tool (dependency-cruiser, cargo-deny, gitleaks) run as a subprocess, and Codebase certifies the delegate through the delegate's own self-test. Findings are also available as SARIF and as GitHub workflow annotations.

## Why

Fine-grained import rules and secret scanning are solved problems (DEC-0012, DEC-0033). Codebase decides which tool runs, with which config, and proves it still catches what it should.

## Constraints

- A delegate rule declares `delegate = { task = "...", selftest = "..." }`. The task runs as a subprocess, with a strict environment and no cache (the engine does not exist yet). A missing tool is exit code 4 with the install command, never a pass.
- Certification: a delegated rule passes `codebase rules test` only if its selftest fixtures (a passing and a failing tree) give the expected tool result.
- The tool's native output is mapped to findings (rule id, path, line, message); unmapped output is kept in the finding's `detail`.
- SARIF 2.1.0 output validates against the official schema; GitHub annotations use the `::error file=,line=::` workflow commands, escaped.
- No tool is downloaded by this mission; tools are found on `PATH` (toolchain management is INI-0003).

## Out of scope

Downloading tools. Caching. Parsing source code for import graphs in Codebase itself.

## Context

`design/03` §3.5, §5; `design/08` for SARIF use in CI; `design/10` §4.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | reports are golden-tested in text, JSON, SARIF and GitHub formats | `cargo nextest run -p codebase-report` with `insta` snapshots, plus SARIF validated against the 2.1.0 JSON Schema in the test |
| J2 | delegate rules run and are certified | `cargo nextest run -p codebase-rules --test delegate` with a fake delegate script (always available) and, when present on `PATH`, dependency-cruiser and cargo-deny fixtures; missing tool gives exit 4 |
| J3 | a delegated import rule is certified end to end | `cargo nextest run -p codebase-rules --test delegate_depcruise` (skipped with a notice when dependency-cruiser is not on `PATH`, required in CI): the self-test fixtures give the expected result and a wrong config makes the self-test fail |

## Stop when

A delegate tool cannot be run with a strict environment. The certified result depends on the tool's version in a way that cannot be pinned.

## Log

(empty)
