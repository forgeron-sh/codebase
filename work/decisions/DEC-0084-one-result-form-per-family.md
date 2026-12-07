+++
id = "DEC-0084"
title = "Each family of duties has one result form, exchanged in an open standard: SARIF, JUnit or CTRF, lcov, OSV and CycloneDX"
status = "accepted"
kind = "architecture"
gain = "Results stay the same when a tool changes; licences, audit, secrets and tests no longer have to be squeezed into the shape of a linter's diagnostic."
risk = "Five result types instead of one; each needs a parser, a renderer for the existing outputs (terminal, report, annotations) and fixtures."
size = "M"
size_means = "The result type per family and its parsers, built family by family as the duties arrive; the diagnostic type of MIS-0092 stays as the first of them."
review_if = "A duty appears whose output fits none of the families, or one family's standard is abandoned upstream."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

DEC-0073 makes every engine report through one diagnostic type, `codebase-diagnostic/1`. That fits format, lint and typecheck, but not tests (counts, durations, failures), coverage (lines), the bill of materials or vulnerabilities. RES-0001 found that every system surveyed forces licences, audit and secrets into the linter shape, and RES-0002 lists the open standards each family already has: SARIF 2.1.0 (emitted natively by Biome, Oxlint, Ruff, golangci-lint, Gitleaks and osv-scanner), JUnit XML, TAP and CTRF for tests, lcov and Cobertura for coverage, CycloneDX and SPDX for SBOMs, the OSV schema for vulnerabilities.

This decision amends DEC-0073: the diagnostic stays, as the result of the first family.

## Decision

Duties are grouped into five families; each has one result form in Codebase and one exchange standard:

| Family | Duties (first ones) | Result in Codebase | Exchange |
| --- | --- | --- | --- |
| code | format, lint, spelling, markdown, yaml, shell | diagnostics with ranges and edits (`codebase-diagnostic/1`) | SARIF 2.1.0 |
| project | typecheck, test, coverage, generated-up-to-date | diagnostics (typecheck), a test report, a coverage report, a verdict | SARIF, JUnit or CTRF, lcov |
| architecture | boundaries, unused-code, cycles | diagnostics | SARIF |
| supply chain | secrets, licences in, licence out, audit, sbom | diagnostics, a vulnerability list, an SBOM | SARIF, OSV, CycloneDX |
| repository | commit-msg, hygiene, conformance, work-method | diagnostics or a verdict | SARIF |

A duty's contract names its family; an adapter's parser must produce that family's form. Every form maps to the existing outputs (terminal, `--report-md`, annotations, check runs, JSON). A family's form is added with the first duty that needs it, not before.

## Options set aside

- **One diagnostic type for everything (DEC-0073 alone)**: a test run or an SBOM loses its structure when flattened into findings.
- **Pass each tool's native output through**: then the result changes with the tool, the opposite of the goal.
- **An own exchange format**: the open standards exist and tools already emit them.

## Consequences

`codebase run test` reports counts and failures, not only findings; a fleet view can compare coverage or vulnerabilities across repositories. `dev`, `build`, `deploy` and `publish` are not duties and have no result family: they are tasks.

## Delta

- `+ CNV-0002` A duty belongs to one of five families (code, project, architecture, supply chain, repository); its adapters produce that family's result form.
- `+ Libraries and tools`: SARIF 2.1.0, JUnit XML, CTRF, lcov, OSV, CycloneDX as exchange formats, ring `adopt` for SARIF and JUnit, `assess` for the others.
