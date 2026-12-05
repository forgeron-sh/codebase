+++
id = "DEC-0070"
title = "Dependency health: delegate the audit, generate the SBOM from the model, state the policy in the contract"
kind = "architecture"
status = "proposed"
supersedes = []
affects = ["INI-0014", "design/18"]
+++

## Context

Licences of dependencies live in per-ecosystem configs (`deny.toml`), there is no audit and no SBOM, and the model already knows every project, external and edge.

## Choice

1. The licence and advisory policies are contract sections (`[licences.dependencies]`, `[audit]`) rendered to the native engine (cargo-deny, osv-scanner) behind a tool slot, as DEC-0069.
2. The audit is a network step: `doctor` class, never part of `check` and never in pre-commit; a cached pass lives at most `audit.max_age`.
3. `codebase sbom` is built in, CycloneDX, deterministic, from the model. Waivers have an owner and an expiry (DEC-0017).

## Consequences

A scheduled CI workflow runs the audit because an advisory can fail a repository that did not change. Revisit if the model lacks transitive data an SBOM consumer needs.

Not settled until the owner accepts it; it waits for INI-0014.
