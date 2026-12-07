# 01. Vision and scope

## 1. Positioning in one paragraph

Codebase is the contract of a repository. One file says what the repository must be (its kinds of project, the files each carries, who may depend on whom, the licence of each folder, the toolchains it pins, the tasks it runs). The binary creates repositories that way, certifies that they stay that way, updates them when the standard changes, and shows where every repository of an organisation stands. Execution (tasks, toolchains, cache) is part of the product, but it is the part that must earn its place, not the part that defines it.

The market gap, from the landscape research and confirmed again here: no maintained tool combines repo-content conformance, template update and fleet view across languages. Repolinter is archived [RL1]; Scorecard is security posture per repo [OS1]; moon, Turborepo and Nx check only their own workspace in their own vocabulary [M6][T10][N6]; Copier and cruft update templates without policy [CP1][CR1]; GitHub itself has no template sync [X68]. The execution space, in contrast, is crowded and free: Turborepo and Nx are MIT [X64], moon and proto are MIT [M4][PR1], bazel-remote is Apache-2.0 [X46].

## 2. Users and jobs to be done

| User | Job | What they do today | What Codebase gives |
| --- | --- | --- | --- |
| **Platform/DevEx lead** of a 20 to 500 repo org | "Every repo has the same skeleton, and I can see who drifted" | a template repo, a wiki page, copy-paste, a spreadsheet | `codebase status` across the org, one policy repo, update PRs |
| **Maintainer of a polyglot monorepo** (Forgeron-shaped) | "The rules of my repo are mechanical, not tribal" | 8 bespoke check scripts, dependency-cruiser, moon, lefthook, commitlint [I1] | one contract, one `check`, fewer config files |
| **Agent-heavy team** (the owners) | "An agent creating a package gets it right first time; a rule that fails tells it how to fix it" | AGENTS.md prose, review comments | rules with `fix` text, `codebase explain`, MCP server, scaffolds |
| **Open-source maintainer** | "My repo is well-formed (SECURITY, CoC, templates) without me remembering" | GitHub community profile, Scorecard | base layer, `check` in CI, SARIF |
| **Forgeron customer** (one repo per customer holding all its tools, reframing §0 [I1]) | "My tools repo stays compatible with the platform as it evolves" | `forgeron init`, manual upgrades | Forgeron ships a Codebase layer; `update` PRs carry platform changes |

The last row is the most interesting product insight of this study: Forgeron's reframing makes "one customer = one repository with many tools" the norm [I1]. Every Forgeron customer repo is a fleet member whose standard (the Forgeron layer) changes with each platform release. That is a recurring, paid-adjacent use case the owners control. See [09](09-service-and-fleet.md) §1 and [15](15-open-questions.md) Q3.

## 3. What Codebase is not (non-goals)

| Non-goal | Why | Call instead |
| --- | --- | --- |
| A code linter or formatter | oxlint, clippy, ruff, golangci-lint exist; Codebase lints the *workspace* | run them as tasks |
| An import-graph linter inside a package | dependency-cruiser, cargo-deny wrappers, clippy `disallowed-*`, import-linter (Python) exist; Forgeron's 30 folder rules are its domain [I1] | `delegate` rules + self-test certification |
| A secret scanner | detection quality is a full-time job; gitleaks is MIT [X69] | gitleaks as a pinned tool, rule `no-secrets` delegates to it |
| A dependency updater | Renovate, Dependabot | rule: an update config exists and extends the org preset |
| A publishing tool (amended by DEC-0088: Codebase plans and prepares releases through a release adapter, release-please first) | registries' own tools: `npm publish`, `cargo publish`, `wrangler deploy` | tasks of a `publish` workflow triggered by the release |
| A vulnerability or licence scanner of dependencies | osv-scanner (Apache-2.0), cargo-deny (Apache-2.0) [X69] | delegate |
| Remote execution | Bazel/Buck2 territory, many person-years [RA1] | REAPI cache only |
| A macOS sandbox | `sandbox-exec` is deprecated [X41]; Endpoint Security needs a restricted entitlement [X41] | honest "no sandbox" + Linux observe mode in CI |
| A build system for languages | cargo, tsc, go build | tasks call them |
| A CI provider or a hosted runner | Earthly's hosted compute shut down [E1]; Nx sells machine-minutes [N9] | integrate with GitHub Actions |
| A developer portal (Backstage) | catalog, docs, plugins: different product | export the fleet model as JSON a portal can read |

## 4. Product versus internal tool

An internal tool needs to work for the owners' four repos. A product needs, in addition:

1. **A first ten minutes that works without the owners' context** ([10](10-developer-experience.md) §1): install script, `codebase new`, a passing `check`, all on macOS, Linux and Windows.
2. **Neutral defaults.** The base layer must not hard-code Bloomery choices (Apache-2.0 + AGPL, bun, Cloudflare, French conventions). Bloomery's layer is one policy repo among others.
3. **Stability promises**: schema versioning (02 §7), exit codes, JSON output schema, a compatibility policy ([11](11-architecture-and-codebase.md) §10).
4. **Documentation as a product** and error messages with codes and links.
5. **Supply-chain credibility**: signed releases, provenance, an SBOM, a security policy; more so if it downloads toolchains ([05](05-toolchains.md), [07](07-sandbox-and-trust.md)).
6. **A name that can be searched, trademarked and installed** ([13](13-forgotten-and-wrong.md) §N): today it cannot.
7. **Migration paths** from moon, Turborepo, Nx, Copier ([10](10-developer-experience.md) §9).
8. **Someone to answer issues.** With one to three developers across five products, this is the binding constraint ([13](13-forgotten-and-wrong.md) §B1).

## 5. Open-core boundary

The line I recommend, and why each side is there:

| Open source (Apache-2.0) | Hosted / paid |
| --- | --- |
| CLI: `new`, `add`, `check`, `update`, `status --local`, `run`, toolchains, local cache, REAPI client | Fleet dashboard with history, trends, ownership views |
| Policy and layer format, the official base/ts/rust layers | Org-wide update bot as a service (scheduling, batching, merge queue awareness) |
| GitHub Action (check, SARIF, annotations, publish status JSON) | Hosted REAPI cache with trusted-ref auth, quotas, multi-tenant |
| Self-hostable cache server (single binary) | Policy gates and ruleset sync across orgs (Enterprise) |
| `codebase status --org` reading CI-published JSON (no server) | Test analytics and flaky history across repos |
| MCP server | SSO, audit log, retention |

Reasoning:

- **Everything a single repository needs is free.** A conformance tool that charges per repo for `check` will not be adopted; the community norm is free CLIs (Turborepo, Nx, moon all MIT [X64]).
- **The cache server is free and self-hostable.** The free-cache norm (Vercel's free remote cache, bazel-remote) [T4][X46] makes paid self-host caching unsellable; moonrepo discontinued its paid cache (secondary [X66]); Earthly's hosted compute closed [E1]. The hosted cache is a convenience, priced at cost plus margin, not a profit centre.
- **What is paid is what needs a server and many repos**: history, the bot, cross-repo analytics, gates. This is where Nx Cloud makes its money too [N9].
- **Licence of the service code**: AGPL-3.0, following Forgeron's D-085 pattern (Apache for what users import, AGPL for the platform) [I1], or closed. I recommend AGPL: it costs little and keeps the self-host story honest; owners decide ([15](15-open-questions.md) Q4).

## 6. Naming and branding consequences

Detailed in [13](13-forgotten-and-wrong.md) §N. In short, verified on 2026-11-22: `hallmark` is taken on npm (a Markdown style linter and fixer, GPL-3.0, by vweevers, last change 2025-10-17 [X1][X71]), on crates.io (Nix binary-cache primitives [X2]), on PyPI [X3]; a 59k-star GitHub repo `Nutlope/hallmark` is an AI coding-agent skill [X4], i.e. squarely in the agent-tooling space; and Hallmark Licensing's HALLMARK+ registration appears to cover Nice classes 9 and 42 (software, SaaS) (secondary [X5]). The existing DEC-0001 already notes the registry collisions and plans a `bloomery` scope, but crates.io `bloomery` is also taken (a Java build system [X2]).

Consequence: **keep "Codebase" as a codename and choose the public name before the first public release** (DEC-0005). Candidates and checks in [13](13-forgotten-and-wrong.md) §N. Every user-visible string (binary, file names `codebase.toml`, env vars `CODEBASE_*`, error codes `CBK-`) is produced from one constant so the rename is mechanical; the design uses `codebase` throughout for readability.

## 7. Success criteria

Measurable, with dates relative to the start of implementation (estimates):

| When | Criterion |
| --- | --- |
| Tier 1 exit (~3 months) | `codebase new` and `add` build an online-shop example that passes `codebase check`; twelve injected violations (dependency rules, licences, pinning, documentation, waivers) are each reported exactly with a working fix; dependency-cruiser is certified through its self-test; a Rust-only variant passes with the Rust layer (MIS-0008) |
| Tier 1 exit | `codebase new` → `codebase check` passes on macOS, Linux, Windows in CI |
| Tier 2 exit (~5 months) | a base-layer change reaches all owners' repos as `update` PRs; ≥ 80 % merge without manual conflict resolution |
| Public beta | 10 external repos outside the group run `check` in CI for 4 weeks; median time-to-first-green under 15 minutes (measured by a usability session, not telemetry) |
| Engine tier gate | zero known false cache hits on the differential corpus ([06](06-engine.md) §15) before the cache is on by default; the 8-week soak was dropped by DEC-0066 (on once the tests and the corpus are green, MIS-0061) |
| Product | one paying organisation, or one Forgeron customer cohort using a Forgeron layer, within 12 months of public beta; otherwise revisit the service tier ([12](12-roadmap.md) §6) |

Non-metrics: GitHub stars, total downloads. Install counts lie (CI re-downloads); repositories with a green `check` in CI do not.

## 8. Decisions of this file

1. **The product is conformance + scaffold + update + fleet; execution is a later, gated tier** (DEC-0002 as existing, sharpened). Counter: the owners want fewer tools, and execution is where the daily friction is. Answer: the evidence in the owners' own repos is that execution is not where Codebase adds value first: Forgeron's CI runs a sequential list of scripts with moon used for `typecheck` only [I1]; Fonderie runs `cargo xtask check` and cargo caches by itself [I2]. Change my mind if a dogfooding month shows the check/update tiers are unused while people ask for `run`.
2. **Open-core line: everything one repo needs is free; many-repo services are paid.**
3. **Rename before public release.**
4. **Forgeron customer repos are the first external fleet**, ahead of generic platform teams, because the owners control both sides.
5. **No secret scanner, no release tool, no dependency updater, no code linter**: delegate and certify.
