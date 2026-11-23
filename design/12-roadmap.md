# 12. Roadmap

Tiers become Jig initiatives (`INI-`), milestones become Jig missions (`MIS-`) whose acceptance checks are written in `checks.toml` and frozen at `ready`, before any implementer starts [I3]. INI-0001 already exists in Codebase's `.jig/` (contract, check and scaffold, proven on Forgeron and Fonderie) [I5]. All efforts are **estimates** for one experienced Rust developer working with agents, assuming Jig-style missions; they are reasoning, not measurements.

## 1. Ordering rationale

1. **Certify before execute.** The market gap is conformance, update and fleet (01 §1). The owners' repos get immediate value from `check` (≈ 45 files removed from Forgeron, 02 §4) and none from an engine yet (Fonderie: cargo caches; Forgeron: moon used for typecheck only [I1][I2]).
2. **Update before fleet.** A fleet view without a way to act on it is a dashboard of guilt.
3. **Runner before cache.** An uncached, correct runner with toolchains and the resource broker replaces moon, proto, lefthook and the lock script on Forgeron. The cache is the risky part and comes behind a gate.
4. **Remote cache after a clean local cache.** Remote multiplies the damage of a false hit.
5. **Service last, and only with a fleet that wants it** (Forgeron customers).

## 2. Initiatives

| Id | Title | Entry criteria | Exit criteria | Effort (estimate) |
| --- | --- | --- | --- | --- |
| **INI-0001** (exists) | v0: contract, check, scaffold on Forgeron and Fonderie | design accepted (decisions DEC-0005 to DEC-0013 accepted or rejected); name decision taken or deferred explicitly | see §3; `check` replaces `templates:check`, pins, project-level import rules on Forgeron; certifies dependency-cruiser + self-test; Fonderie passes with the Rust layer; `new` output passes its own check on 3 OSes; JSON Schema published | 10–14 weeks |
| INI-0002 | Evolve and fleet | INI-0001 done; base layer v1 used by the 5 group repos | `update` with three-way merge, migrations, `check-update`; `status --org` from CI artifacts; one base-layer change rolled to all group repos by `fleet update` PRs, ≥ 80 % without manual conflict | 6–9 weeks |
| INI-0003 | Toolchains and runner (no cache) | INI-0001 done | `codebase setup/exec/run` with own Node/Bun/tools, rustup/uv/GOTOOLCHAIN delegation, lock per platform; task graph, strict env, resource broker, workflows; Forgeron's `bun run check` and pre-push run through `codebase run check`; `.prototools`, `.moon/`, `moon.yml`, lefthook, lock script deleted from Forgeron | 8–12 weeks |
| INI-0004 | Local cache behind a gate | INI-0003 done; corpus of ≥ 15 repos assembled | machine-wide CAS shared by worktrees; keys per spec; `--summarize`, `explain hash`; differential corpus clean 8 consecutive weeks → cache on by default | 8–12 weeks + 8 weeks soak |
| INI-0005 | Public beta | INI-0002 and INI-0003 done; rename decided; docs site; installers signed | 10 external repos run `check` in CI for 4 weeks; migration importers for moon, turbo, Copier | 6–8 weeks (overlaps) |
| INI-0006 | Remote cache and CI | INI-0004 cache on by default | REAPI client tested against bazel-remote; trusted-ref policy; Action with annotations/SARIF; sharding; flaky detection; observe mode in scheduled CI | 8–12 weeks |
| INI-0007 | Service | ≥ 1 committed fleet customer (a Forgeron cohort or a paying org) | GitHub Apps, hosted fleet with history, hosted bot, hosted cache front; DPA and EU hosting | 12–20 weeks |
| INI-0008 | Sandbox and plugins | demand evidence (3 requests) | Linux Landlock levels; WASM ecosystem plugins; Starlark L3 | 8–12 weeks |

Total to INI-0006 for one developer: roughly 12–18 months of calendar time including soak periods. With three developers, INI-0003/0004 can run in parallel with INI-0002, bringing it to 8–12 months; INI-0007 needs at least one person who is not also maintaining the CLI.

## 3. INI-0001 as missions

Each row is a Jig mission; checks named are in `checks.toml` ([11](11-architecture-and-codebase.md) §13), frozen at `ready`.

| Mission | Objective | Milestones → checks | Depends on | Risk tier |
| --- | --- | --- | --- | --- |
| MIS-0001 contract | schema types, parse, unknown-key errors with suggestions, JSON Schema export, `check --contract` | J1 `contract-parse`, J2 `contract-schema-export` | — | T1 |
| MIS-0002 model | git index FileSource, npm and Cargo readers, kinds by glob, edges with provenance, `workspace --json` | J1 `model-npm-cargo`, J2 differential vs `cargo metadata` | MIS-0001 | T1 |
| MIS-0003 L1 rules | requires/forbids/mentions/paths/deps.rule/versions/licences/toolchain pins/commit-msg, waivers, severities, exit codes | J1 `rules-selftest`, J2 `forgeron-parity` | MIS-0002 | T1 |
| MIS-0004 delegate rules + reports | delegate tasks (subprocess, no cache), SARIF/JSON/GitHub output | J1 golden reports, J2 `forgeron-parity` incl. dep-cruiser certification | MIS-0003 | T1 |
| MIS-0005 CEL | L2 expressions with the documented API | J1 expressions self-tests; Bench BN-01 verdict prerequisite | MIS-0003 | T1 |
| MIS-0006 templates and new/add | MiniJinja wrapper, layers, composition, ownership, answers | J1 `new` → `check` green (3 OSes), J2 golden renders | MIS-0001 | T1 |
| MIS-0007 base, ts, rust, jig layers | the official layers, with rules and fixtures | J1 every rule has fixtures, J2 `dogfood` | MIS-0006, MIS-0003 | T1 |
| MIS-0008 Fonderie proof | Fonderie passes with the Rust + jig layers (read-only on a copy) | J1 parity on Fonderie copy | MIS-0007 | T0 |

Example mission contract (Jig format [I3]):

```toml
id = "MIS-0003"
title = "Level-1 rules, waivers and exit codes"
initiative = "INI-0001"
objective = """
codebase check evaluates every level-1 primitive of design/03 §3.2 over the workspace model, with severities,
expiring waivers and the exit codes of design/03 §6. On a pinned copy of Forgeron it reports what
templates:check, the toolchain pins and the project-level import rules report, and nothing else.
"""
why = "The certify loop is the product's core; everything else builds on its findings."
decided = ["DEC-0007", "DEC-0009", "DEC-0017"]
constraints = ["Rules are pure functions of the model: no network, no env, no clock except the injected now"]
out_of_scope = ["Level 2 (MIS-0005)", "Delegate rules (MIS-0004)", "Autofix beyond create-from-layer"]
context = ["design/03-workspace-model-and-lint.md#3", "design/02-contract-codebase-toml.md#3"]
touches = ["crates/codebase-rules/", "crates/codebase-report/", "Cargo.toml", "Cargo.lock"]
depends_on = ["MIS-0002"]
assumptions = ["Forgeron's scripts at the pinned commit are the oracle for parity"]
stop_when = ["A rule needs I/O beyond the model", "Parity needs a code-level import graph"]
risk_tier = "T1"
holdout = ["parity-hidden"]

[budget]
revisions_per_milestone = 2
review_revisions = 1
attempts = 2
wall_hours = 10

[[milestones]]
id = "J1"
result = "Every level-1 primitive has a pass and a fail fixture, and `codebase rules test` is green"
check = "rules-selftest"

[[milestones]]
id = "J2"
result = "On the pinned Forgeron copy, findings equal the expected set exactly"
check = "forgeron-parity"
```

Note on INI-0001's current exit criterion 2 ("Every rule Forgeron enforces by script ... import rules ... has an equivalent rule" [I5]): I recommend amending it to "is reproduced or certified through a delegate rule", because the 30 folder-level dependency-cruiser rules should not be reimplemented (DEC-0012). This is a change to an existing initiative and needs the owner.

## 4. What ships open source when

| Milestone | Public artefact |
| --- | --- |
| INI-0001 done | nothing public yet (name undecided); internal use on group repos |
| Rename decided | repository public under the final name, Apache-2.0; JSON Schema URL |
| INI-0005 | 0.x releases, installers, docs, Action; layers `base`, `ts`, `rust`, `jig` |
| INI-0006 | REAPI client, `cache serve` (self-host), observe mode |
| INI-0007 | service (AGPL-3.0 or closed, owners' call) |

Releasing before the rename creates a name users learn and a crate/npm squat problem (13 §N).

## 5. Dogfooding milestones

| Milestone | Repo | What changes there | Proof |
| --- | --- | --- | --- |
| D1 (INI-0001) | Codebase | `codebase check` in its own CI | `dogfood` check |
| D2 (INI-0001) | Forgeron | `codebase.toml` added alongside existing tooling; `codebase check` in CI next to `bun run check` | parity for 4 weeks |
| D3 (INI-0001) | Fonderie | `codebase.toml` with Rust + jig layers; base files (README, SECURITY, CONTRIBUTING) that Fonderie lacks are added by `--fix` | green |
| D4 (INI-0002) | Jig, Bench | enrolled; first `fleet update` PRs to all five | merged PRs |
| D5 (INI-0003) | Forgeron | `.prototools`, `.moon/`, 39 `moon.yml`, lefthook, `pre-push.sh`, `with-check-lock.sh` removed; CI uses `codebase setup` | one month without reverting |
| D6 (INI-0004) | Forgeron + agent worktrees | shared store across `.claude/worktrees/*` | hit rate across worktrees reported by `cache stats` |
| D7 (INI-0007) | Forgeron customers | the `forgeron-tools` layer and bot PRs on a pilot customer repo | pilot |

Forgeron changes are Forgeron missions, decided in Forgeron's DECISIONS.md, not done from Codebase's side.

## 6. Kill criteria and checkpoints

| Checkpoint | Question | Kill / pivot if |
| --- | --- | --- |
| End of INI-0001 | Do the group's repos use `check` daily? | `check` is disabled or ignored in two of three repos after 4 weeks: the contract is wrong; stop and redesign before INI-0002 |
| End of INI-0003 | Is owning execution still worth it? | Forgeron's CI is slower or flakier with `codebase run` than before, or the runner work exceeded 1.5× estimate: freeze the engine at "runner, no cache" and recommend moon/turbo for caching |
| INI-0004 soak | Is the cache trustworthy? | any false hit in the corpus in weeks 5–8 resets the soak; two resets: ship without cache by default and re-evaluate (fallback: `export moon`/turbo for cache users) |
| 6 months after public beta | Is there a product? | fewer than 10 external repos with `check` in CI and no fleet customer: keep it as the group's internal tool, stop INI-0007 |
| Any time | Turborepo or GitHub ships repo conformance + template sync | re-scope to what remains unique (likely fleet + update across ecosystems) |
| Any time | the owners' portfolio | if Forgeron's roadmap slips because of Codebase, pause Codebase after the current mission (13 §B1) |

## 7. Staffing assumptions

| Team | Plan |
| --- | --- |
| 1 developer (the owner, part-time across five products) | INI-0001 and INI-0002 only in the first 6 months; engine work only if Forgeron's own milestones are on time. Realistic calendar: INI-0001 in 4–5 months part-time |
| 2 developers | one on certify/update/fleet, one on toolchains/runner; cache starts month 6 |
| 3 developers | as above plus one on CI/remote/service from month 8; one person owns the differential corpus as a standing duty |

Agents do the missions; humans author contracts and checks, score, approve T2, and own the corpus. Jig's model makes this explicit: the author writes the checks before work, and the implementer cannot change them [I3].

## 8. Decisions of this file

1. **Order: certify/scaffold → update/fleet → toolchains + uncached runner → local cache (gated) → remote cache/CI → service.**
2. **Tiers are Jig initiatives; milestones are missions with frozen checks; INI-0001's import-rule criterion is amended to "reproduced or certified"** (owner's call).
3. **Nothing public before the rename.**
4. **Explicit kill criteria at each tier, with a fallback that keeps the contract (export to moon/turbo) if the engine fails.**
