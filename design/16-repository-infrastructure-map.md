# 16. The repository infrastructure map

Written 2026-12-05 at the owner's request: Codebase as a "supertool" that absorbs the infrastructure a repository carries, beyond the hooks that started the question. This file maps the candidates, ranks them by value and effort, says what already exists, and recommends an order. [19](19-capabilities-and-engines.md) is the central piece (capabilities and interchangeable engines); [17](17-git-hooks-and-secrets.md) and [18](18-dependency-health.md) are its first consumers. On 2026-12-05 the owner accepted DEC-0067 to DEC-0074, with the recommended answer to each open question, and the order of section 3. Efforts are estimates for one developer working with agents.

## 1. What "absorb" means here

A repository today is held together by a dozen tools, each with its own config file, its own install step and its own CI job: pre-commit or lefthook or husky, gitleaks, commitlint, Renovate, release-please, cargo-deny or licence scripts, CODEOWNERS linters, editorconfig, a docs checker. The owner's intuition is that Codebase already holds the three things all of them lack in common: a **contract** that says what the repository is, a **model** of its projects and files, and a **runner with a cache** that executes things on the right files. A tool is absorbed when its job becomes one of four forms of the contract, so that it needs no config file of its own:

| Form | What it is | Example already in the repository |
| --- | --- | --- |
| rule (L1/L2) | a content-level check of the model, run by `check`, with a fix text and waivers | `no-env-files`, `codeowners-covers`, `commit-msg` |
| task | a command with inputs and outputs, run and cached by `run` | `fmt`, `clippy`, `suite` |
| delegate | an external tool, pinned in `codebase.lock`, wrapped as a task and a rule, certified by a self-test | `no-secrets` over gitleaks, dependency-cruiser |
| workflow | a graph of the above, with `needs`, `matrix` and `when`, the same on a laptop and in CI | `check` (INI-0012) |

Three rules keep the idea from becoming a swamp:

1. **Wrap, pin, certify; do not rebuild a specialised engine.** A secret scanner, a vulnerability database, a dependency-update bot are years of work and have maintainers (DEC-0003, DEC-0033). Codebase owns the contract, the schedule, the cache, the report and the fix text, and delegates the detection. The exception is a check that is a few lines of the model (a file over a size, a conflict marker): a rule.
2. **One definition, two places.** A thing absorbed runs locally and in CI from the same text of `codebase.toml`. A feature that needs a second definition for CI is not absorbed.
3. **Level of dependence decides the command** (`design/03` §3): content-level checks go in `check`; checks that need the machine, the network or the forge go in `doctor` or in a task. This is why a hook can run `check --staged` and never a vulnerability lookup.

The risk is the one `design/13` names as B1: one developer, several products. The ranking below therefore favours what reuses machinery that exists and merges in small missions, over what opens a new domain.

## 2. The map

Value: what the owner's repositories and the first external users gain (H, M, L). Effort: S under a week, M one to three weeks, L over three. "Exists" is checked against the repository on 2026-12-05.

| # | Feature | Today | Gap | Value | Effort | Risk |
| --- | --- | --- | --- | --- | --- | --- |
| F0 | **Capabilities and engines**: the contract requires `format`, `lint`, `static-analysis`, `test`, `secrets`... per kind of project, and pinned, swappable engines provide them with no tool config file in the repository, one report and one cache | delegate rules (DEC-0012, DEC-0033), tool manifests and the lock, workflows, the cache, SARIF and check-run reports | the engine adapter, the diagnostic type, requirements, config rendering, the first engines | H | L (6 to 8 weeks) | T1 |
| F1 | **Git hooks** (pre-commit, commit-msg, pre-push) replacing pre-commit, husky, lefthook | `[hooks]` sketched in `design/02` §3.11; `check --staged`, `commit-msg`, `run --affected`, the cache and the stat cache exist | the dispatcher, install and coexistence, staged-file scope, the workflow as a hook, the speed budget | H | M | T2 (writes in `.git/`) |
| F2 | **Secret scanning** (gitleaks and its successors) | `no-secrets` rule over `gitleaks dir` (DEC-0033), `no-env-files`, secret masking in logs and cache upload | staged and push-range modes, the tool pinned in the registry, baseline and waivers, a swappable engine | H | S to M | T2 |
| F3 | **Repository hygiene** (what the `pre-commit-hooks` repository does: large files, conflict markers, private keys, case collisions, symlinks, BOM, executable bit) | L1 primitives `forbids`, `file_matches`, `paths` | three or four new primitives (`max_size`, `forbids_content`) and a base-layer rule set | M | S | T1 |
| F4 | **Dependency health**: licence allow-list, vulnerability audit, SBOM | licence rules (`licence`, overrides), `deny.toml` in this repository, the model knows externals (`design/13` E8) | an audit task over osv-scanner or cargo-deny, a policy section, a CycloneDX export | H | M | T1 |
| F5 | **Release and versioning**: certify that a release config exists; plan a release from Conventional Commits; changelog | `commit-msg` (Conventional Commits), layer `CHANGELOG.md`, Codebase's own release process (DEC-0042, v0.1.0 and v0.2.0 shipped by hand) | certify first (a rule), `codebase release plan` second, never the publish step | M to H | M, then L | T2 for publish |
| F6 | **Forge policy as code**: rulesets, branch protection, required check, secret scanning enabled, CODEOWNERS enforcement | CODEOWNERS covers (`codeowners-covers`), `[ci] required_check` in the contract, `codebase-github` crate (checks API) | `doctor --forge` comparing the contract with the settings, `codebase ci apply` later | M | M | T2 (writes to the forge) |
| F7 | **Generated-files freshness** (docs, schemas, examples, lockfiles that are derived) | `cargo xtask shop --check` for `examples/`, `codebase.lock` check | a generic `generated` declaration: a task and the paths it writes, checked clean by a rule and by the hook | M | S | T1 |
| F8 | **Commit and PR conventions beyond the message**: scopes from projects, DCO sign-off, branch names, PR title, protected-branch commit refusal | `commit-msg` with `scopes = "projects"` | `protect-branch`, `signed-off`, PR title rule in the Action | M | S | T1 |
| F9 | **Dev environment**: bootstrap, post-checkout setup, `.env.example` consistency, devcontainer or mise export | `setup`, `exec`, `activate`, `doctor`, tools in the lock | `post-checkout` and `post-merge` hooks that run `setup` when the lock changed; an env-example rule; exports are L | M | S to M | T1 |
| F10 | **Docs conformance**: README and AGENTS.md shape, link check of local links, docs-freshness | `agents-md-has-title`, `claude-md-is-alias`, README in the layers | a local-link rule; external link checking stays out (network) | L to M | S | T1 |
| F11 | **Agent interface**: MCP server, structured hook output for agents | AGENTS.md and CLAUDE.md rules, `--json` everywhere, update handoff guide | DEC-0034 is `proposed`; the hook output contract is in 17 | M | M | T1 |
| F12 | **Dependency updates** (a Renovate-like bot) | `tool outdated`, the layer update bot (DEC-0045), Renovate coexistence documented in `design/09` | a general updater competes with Renovate and Dependabot, which GitHub ships (`design/13` B3) | L | L | n/a: **do not build**, document the coexistence |
| F13 | **Licence headers** (SPDX per file) | none | a rule over file heads, fixable | L | S | T1 |
| F14 | **Fleet, affected, CI, sharding, remote cache** | INI-0009, INI-0006, the Action (MIS-0062) | planned and in flight | H | in plan | |
| F15 | **Scaffolding and update** | done (INI-0001, INI-0002, INI-0011) | Python and Go layers wait for demand (Q12) | | | |

## 3. Ranking and recommended order

Ordering principle: first the model that everything else is an instance of (F0), then what touches every commit (daily value, and where a slow or wrong tool is dropped), then what a repository gets wrong silently (secrets, dependencies), then what is periodic (releases, forge settings). The first version of this order (2026-12-05 morning) put the hooks first; the owner's proposal of capabilities and engines, made the same day, changed it, because hooks, secrets and dependency checks are all capabilities with engines.

1. **F0 capabilities and engines** (INI-0015, [19](19-capabilities-and-engines.md)), with the fast engines chosen by benchmark (19 section 12). The hook dispatcher (MIS-0068) and the hygiene rules (MIS-0071) have no dependency on it and run in parallel from the start.
2. **F1 hooks, F3 hygiene, F8 conventions** (INI-0013, [17](17-git-hooks-and-secrets.md)). Hook steps are capabilities from MIS-0069.
3. **F2 secrets** (INI-0013): the `secrets` capability, gitleaks first.
4. **F4 dependency health** (INI-0014, [18](18-dependency-health.md)): `licence` and `audit` are capabilities.
5. **Editors and agents** (INI-0016): MCP, editor compatibility mode, then a measured spike on an LSP proxy.
6. **F7 generated freshness and F9 post-checkout setup.** Small, ride on the hook machinery.
7. **F5 release certify**, then `release plan`. After INI-0006 (CI and remote cache).
8. **F6 forge policy.** The read path (`doctor --forge`) can come earlier.
9. F10, F13 opportunistic; **F12 (a dependency-update bot): do not build.**

What would change this order: if the owner's repositories hurt most from slow pre-push runs rather than from missing checks, the pre-push half of INI-0013 and the cache budget come before F0's second half.

## 4. What the supertool is not

Not a CI provider, not a replacement for GitHub's own secret scanning or Dependabot on the forge side (they run where Codebase cannot be bypassed; Codebase is the fast local mirror and the one definition), not a plugin marketplace of third-party hooks (the pre-commit ecosystem has thousands; Codebase's answer is a pinned tool plus a task, see 17 §11), not a service before INI-0007.

## 5. Decisions

| Id | Subject | Status |
| --- | --- | --- |
| DEC-0067 | a hook is a workflow with a hook context; hooks are advisory, CI is the gate | accepted 2026-12-05 |
| DEC-0068 | one dispatcher, coexistence with other hook managers, never the network, a hook never installs itself in CI | accepted 2026-12-05 |
| DEC-0069 | secret scanning behind a swappable `secrets` tool; amends DEC-0033 without superseding it | accepted 2026-12-05 |
| DEC-0070 | dependency health: delegate audit, generate the SBOM from the model, policy in the contract | accepted 2026-12-05 |
| DEC-0071 | capabilities and interchangeable engines | accepted 2026-12-05 |
| DEC-0072 | engine config rendered at run time, not committed; native escape hatch | accepted 2026-12-05 |
| DEC-0073 | one diagnostic type for every engine | accepted 2026-12-05 |
| DEC-0074 | editor and agent surfaces: CLI and MCP, compat mode, LSP proxy on evidence | accepted 2026-12-05 |

The open questions of 17, 18 and 19 were answered on 2026-12-05 by the owner's delegation with the recommended option each (see the end of each file).
