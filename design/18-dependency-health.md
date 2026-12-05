# 18. Dependency health: licences, audit, SBOM

Written 2026-12-05. Proposal for INI-0014, third in the order of [16](16-repository-infrastructure-map.md) §3. Choice: DEC-0070, accepted 2026-12-05; `licence` and `audit` are capabilities of [19](19-capabilities-and-engines.md). It builds on `design/13` E8 (SBOM), `design/01` §1 (osv-scanner and cargo-deny are delegates, both Apache-2.0), DEC-0030 (licences), DEC-0032 (version pinning) and `design/07` §7.

## 1. What exists

- **Licences**: the `licence` rule compares each project's manifest licence with the contract's policy (default, kind, `[[licences.override]]`), and the layers say "no GPL, AGPL or LGPL" in text. Codebase's own `deny.toml` enforces the same on the Rust dependency tree with cargo-deny, run by hand and in CI.
- **Exact versions**: `ecosystems.<n>.exact_versions` (DEC-0032).
- **The model knows externals**: npm and Cargo readers give every project its dependencies with provenance (`design/03`), which is also what an SBOM lists.
- **Tools pinned and checked**: `codebase.lock`, `registry/tools` (so osv-scanner or cargo-deny can be installed the way gitleaks is).

What does not exist: the policy for *third-party* licences in the contract (today it lives in a tool's config, one per ecosystem), a vulnerability audit, an SBOM, and a single report.

## 2. The three jobs and what is delegated

| Job | Engine | Level | Runs where |
| --- | --- | --- | --- |
| Licence policy of dependencies | cargo-deny (`licenses`), `license-checker`-style readers for npm; the policy text is the contract's `[licences.dependencies]` | delegate task rendering a native config, or L1 on manifest data when the lockfile carries the licence | `check --delegates`, CI, pre-push; not pre-commit |
| Vulnerability audit | osv-scanner (lockfiles of every ecosystem, one database) or cargo-deny `advisories` for Rust | delegate task, **needs the network or a local database**: `doctor`-class, never `check` (`design/03` §3) | scheduled CI, pre-push opt-in, `codebase audit` |
| SBOM | **generated from the model**, CycloneDX JSON; no external generator | a built-in command `codebase sbom` | release job, on demand |

Rationale. A vulnerability database is somebody's full-time job; Codebase wraps it, pins it, schedules it and reports it. A licence check needs a policy that is the same for every ecosystem, which is exactly what the contract gives and what bespoke scripts lose. An SBOM is the one piece that is Codebase's own: the model has projects, externals and edges, and an SBOM exporter over a model is a few hundred lines; the research already named CycloneDX 1.7 (ECMA-424).

## 3. The contract

```toml
[licences.dependencies]
allow = ["MIT", "Apache-2.0", "BSD-3-Clause", "ISC", "Unicode-3.0"]
deny  = ["GPL-*", "AGPL-*", "LGPL-*"]          # DEC-0030, the group's stance
exceptions = [{ package = "ring", licence = "ISC AND OpenSSL", reason = "...", expires = "2027-06-01" }]

[audit]
engine = "osv-scanner"        # a tool slot, as `secrets` in 17 §7.2
fail_on = "high"              # none | low | medium | high | critical
ignore = [{ id = "RUSTSEC-0000-0000", reason = "...", expires = "2027-01-31", owner = "@elydelva" }]   # a waiver with an expiry
schedule = "weekly"           # what the generated CI workflow does; hooks never audit

[sbom]
format = "cyclonedx-1.7"
include = "runtime"           # runtime | all
```

An `ignore` and an `exception` are waivers (DEC-0017): an id, a reason, an owner, an expiry, a finding when it expires. The audit is a task with `cache = false` on the network step (its answer changes without any file changing) and a cached pass only inside a short window the contract sets (`audit.max_age`, default 24 h), so a hook that wants it does not hammer the database.

## 4. How it meets the hooks

- pre-commit: only a lockfile or manifest change triggers anything, and only the offline licence check (`when = "staged.any('**/Cargo.lock')"`). Never the audit.
- pre-push: the licence check on affected projects; the audit only if `[hooks.pre-push]` lists it, with its `max_age`.
- CI: the full set, and a scheduled workflow for the audit, because a new advisory fails a repository that did not change. A scheduled failure is a notification, not a red pull request: this is a product decision (Q-D2).
- Fleet: `status --org` can count repositories with an expired ignore or an open critical (`design/09`), which is the first real fleet-wide policy that is not about file layout.

## 5. Missions (outline, in INI-0014)

1. A policy section and the licence check delegate for Rust (cargo-deny config rendered from the contract, certified by a self-test), then npm.
2. Audit task over osv-scanner as a pinned tool, `codebase audit`, waivers and `max_age`.
3. `codebase sbom`, CycloneDX, deterministic output, golden tests on the shop example.
4. The layers and the generated CI: scheduled audit workflow, SBOM attached to releases (DEC-0042).

## 6. Open questions for the owner (answered 2026-12-05: the recommended option of each, by the owner's delegation: licences first, an advisory on an unchanged repository opens an issue, osv-scanner for audit and cargo-deny for Rust licences behind one slot, SBOM from the model)

1. **Q-D1 Scope of the first mission**: licences first (the policy is nearly there and the owner's AGENTS.md already forbids GPL), or the audit first (more visible, more network and noise)?
2. **Q-D2 A new advisory on an unchanged repository**: a scheduled job that opens an issue (recommended), or a red check on the next pull request?
3. **Q-D3 One engine for all ecosystems (osv-scanner)** or the native one per ecosystem where it exists (cargo-deny for Rust)? Recommended: osv-scanner for audit, cargo-deny for licences of Rust, behind the same slot.
4. **Q-D4 SBOM**: generated from the model (recommended, no tool, always in step with the lock) or from the ecosystem's generator (more complete on transitive detail, one per language).
