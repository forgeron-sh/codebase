+++
id = "INI-0014"
title = "Dependency health: licence policy, vulnerability audit and SBOM from the model"
justified_by = ["DEC-0070", "DEC-0030", "DEC-0032", "DEC-0042"]
status = "planned"
+++

## Outcome

The contract holds one policy for the licences of dependencies and one for advisories, whatever the ecosystem. `codebase check --delegates` and CI apply the licence policy, `codebase audit` and a scheduled workflow report vulnerabilities through a pinned engine, and `codebase sbom` writes a CycloneDX document from the workspace model. Waivers have an owner and an expiry. The design is `design/18`.

## Why

A customer of a tool that downloads toolchains asks for an SBOM and a stated dependency policy (`design/13` E8, `design/01` section 5). Licences are policed today by a per-ecosystem config (`deny.toml` here) and by text in the layers; the contract should say it once.

## Entry criteria

DEC-0070 accepted (2026-12-05). `licence` and `audit` are capabilities (DEC-0071), so it starts after MIS-0098 of INI-0015 (an engine runs).

## Exit criteria

1. A repository with Rust and npm projects states its dependency licence policy once, and a dependency under a denied licence is a finding with a fix text, for both ecosystems (first mission).
2. `codebase audit` reports the advisories of every lockfile with the pinned engine, honours an `ignore` with an expiry and fails on `fail_on` (second mission).
3. `codebase sbom` is deterministic: two runs on the same tree give the same bytes; the shop example has a golden (third mission).
4. The generated CI has a scheduled audit and attaches the SBOM to a release (fourth mission).

## Effort

About 4 to 5 weeks (estimate), four missions in a chain.

## Missions (proposed)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0103 | `[licences.dependencies]`, `licence` capability with cargo-deny and an npm reader as engines, self-test | MIS-0098 | T1 |
| MIS-0104 | `[audit]`, osv-scanner manifest, `codebase audit`, waivers, `max_age` | MIS-0103 | T1 |
| MIS-0105 | `codebase sbom`, CycloneDX 1.7, goldens | MIS-0103 | T1 |
| MIS-0106 | layers and generated CI: scheduled audit, SBOM on release | MIS-0104, MIS-0105 | T1 |

## Out of scope

A dependency-update bot (Renovate and Dependabot coexist, `design/09`), a vulnerability database, reachability analysis, signing of the SBOM (DEC-0042).

## Log

- 2026-12-05, design thread: created as `planned` with `design/18` and DEC-0070 `proposed`.
