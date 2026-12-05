# 12. Roadmap

Tiers are initiatives (`INI-`), milestones are missions (`MIS-`) whose acceptance checks are written first and frozen while the mission runs (`work/README.md`). INI-0001 to INI-0009 are in `work/initiatives/`; the missions of INI-0001 (MIS-0000 to MIS-0008, done) and of INI-0002 (MIS-0009 to MIS-0017) are written in `work/missions/`. INI-0009 (the fleet) was split out of INI-0002 on 2026-11-23 and keeps the next free number, so the numbers do not follow the order of the work. All efforts are **estimates** for one experienced Rust developer working with agents; they are reasoning, not measurements.

## 1. Ordering rationale

1. **Certify before execute.** The market gap is conformance, update and fleet (01 §1). The owners' repos get immediate value from `check` (≈ 45 files removed from Forgeron, 02 §4) and none from an engine yet (Fonderie: cargo caches; Forgeron: moon used for typecheck only [I1][I2]).
2. **Update before fleet.** A fleet view without a way to act on it is a dashboard of guilt. The update of one repository (INI-0002) is finished, with its agent handoff, before the fleet (INI-0009) builds on it.
3. **Runner before cache.** An uncached, correct runner with toolchains and the resource broker replaces moon, proto, lefthook and the lock script on Forgeron. The cache is the risky part and comes behind a gate.
4. **Remote cache after a clean local cache.** Remote multiplies the damage of a false hit.
5. **Service last, and only with a fleet that wants it** (Forgeron customers).

## 2. Initiatives

| Id | Title | Entry criteria | Exit criteria | Effort (estimate) |
| --- | --- | --- | --- | --- |
| **INI-0001** (exists) | v0: contract, check, scaffold, proven on a built online shop | decisions of the v0 scope accepted (done 2026-11-23); name decided (DEC-0001, Codebase) | see §3; `new` output passes its own check on 3 OSes; twelve injected violations of the shop example are reported exactly; dependency-cruiser certified through a delegate rule; JSON Schema published | 10–14 weeks |
| INI-0002 | Update and agent handoff | INI-0001 done | `update` with three-way merge per ownership, migrations as data, `check-update`; conflicts aborted, continued or handed to an agent through a generated guide, verified by `--continue`; the shop example updated from v1 to v2 clean, conflicting and agent-resolved, on 3 OSes | 4–6 weeks |
| INI-0009 | Fleet | INI-0002 done; base layer v1 used by the group repos; DEC-0029 settled | `status --org` from CI artifacts; `fleet update` PRs to the enrolled repos (custom property, DEC-0045), conflicted ones as drafts with the handoff guide; one base-layer change rolled to all group repos, ≥ 80 % without manual conflict | 3–5 weeks |
| INI-0003 | Toolchains and runner (no cache) | INI-0001 done | `codebase setup/exec/run` with own Node/Bun/tools, rustup/uv/GOTOOLCHAIN delegation, lock per platform; task graph, strict env, resource broker, workflows; Forgeron's `bun run check` and pre-push run through `codebase run check`; `.prototools`, `.moon/`, `moon.yml`, lefthook, lock script deleted from Forgeron | 8–12 weeks |
| INI-0004 | Local cache behind a gate | INI-0003 done; corpus of ≥ 15 repos assembled | machine-wide CAS shared by worktrees; keys per spec; `--summarize`, `explain hash`; differential corpus green → cache on by default (DEC-0066, no week count; MIS-0061) | 8–12 weeks |
| INI-0005 | Public beta | INI-0002 and INI-0003 done; rename decided; docs site; installers signed | 10 external repos run `check` in CI for 4 weeks; migration importers for moon, turbo, Copier | 6–8 weeks (overlaps) |
| INI-0006 | Remote cache and CI | INI-0004 cache on by default | REAPI client tested against bazel-remote; trusted-ref policy; Action with annotations/SARIF; sharding; flaky detection; observe mode in scheduled CI | 8–12 weeks |
| INI-0007 | Service | INI-0009 done; ≥ 1 committed fleet customer (a Forgeron cohort or a paying org) | GitHub Apps, hosted fleet with history, hosted bot, hosted cache front; DPA and EU hosting | 12–20 weeks |
| INI-0008 | Sandbox and plugins | demand evidence (3 requests) | Linux Landlock levels; WASM ecosystem plugins; Starlark L3 | 8–12 weeks |

Total to INI-0006 for one developer: roughly 12–18 months of calendar time including soak periods. Timeline for one developer: INI-0002, then INI-0009 and INI-0003 in either order (INI-0009 needs the group's repositories on the base layer, INI-0003 does not), then INI-0004 to INI-0006. With three developers, INI-0003/0004 can run in parallel with INI-0002 and INI-0009, bringing it to 8–12 months; INI-0007 needs at least one person who is not also maintaining the CLI.

## 3. The initiatives as missions

### 3.1 INI-0001

Each row is a mission file in `work/missions/` with its acceptance checks ([11](11-architecture-and-codebase.md) §13). MIS-0000 (workspace, lints, CI) comes first and is not a milestone of the exit criteria.

| Mission | Objective | Milestones → checks | Depends on | Risk tier |
| --- | --- | --- | --- | --- |
| MIS-0001 contract | schema types, parse, unknown-key errors with suggestions, JSON Schema export, `check --contract` | J1 `contract-parse`, J2 `contract-schema-export` | none | T1 |
| MIS-0002 model | git index FileSource, npm and Cargo readers, kinds by glob, edges with provenance, `workspace --json` | J1 `model-npm-cargo`, J2 differential vs `cargo metadata` | MIS-0001 | T1 |
| MIS-0003 L1 rules | requires/forbids/mentions/paths/deps.rule/versions/licences/toolchain pins/commit-msg, waivers, severities, exit codes | J1 `rules-selftest`, J2 exact findings | MIS-0002 | T1 |
| MIS-0004 delegate rules + reports | delegate tasks (subprocess, no cache), SARIF/JSON/GitHub output | J1 golden reports, J2 exact findings, J3 dep-cruiser certified | MIS-0003 | T1 |
| MIS-0005 CEL | L2 expressions with the documented API | J1 spike TC-01 recorded, J2 expressions, J3 self-tests | MIS-0003 | T1 |
| MIS-0006 templates and new/add | MiniJinja wrapper, layers, composition, ownership, answers | J1 `new` → `check` green (3 OSes), J2 golden renders | MIS-0001 | T1 |
| MIS-0007 base, ts, rust layers | the official layers, with rules and fixtures | J1 every rule has fixtures, J2 `dogfood` | MIS-0006, MIS-0003 | T1 |
| MIS-0008 shop example | an online shop generated by `new`/`add`, twelve injected violations reported exactly, a Rust-only variant | J1 generated and conformant, J2 violations, J3 Rust-only, J4 first ten minutes | MIS-0004, MIS-0007 | T1 |

The mission format is in `work/README.md`; MIS-0003 (`work/missions/MIS-0003-rules-l1.md`) is the model to read.

INI-0001's exit criteria were rewritten around the built shop (the owner's repositories are not the test bed); criterion 2 now accepts "reproduced or certified through a delegate rule" for import rules, because the 30 folder-level dependency-cruiser rules should not be reimplemented (DEC-0012).

### 3.2 INI-0002

Each row is a mission file in `work/missions/`. MIS-0010 and MIS-0014 can run in parallel once MIS-0009 is done; the rest is a chain. The tests build small layer repositories with `git` and tags, so the three-way merge is tested with `git:` layers; a `path:` layer falls back to the two-way merge of `design/04` §5.4 until the owner settles DEC-0050.

| Mission | Objective | Milestones → checks | Depends on | Risk tier |
| --- | --- | --- | --- | --- |
| MIS-0009 update inputs | old render verified by the recorded hashes, new render, new answers, working tree, the plan per file, latest tag | J1 crate boundary, J2 `inputs`, J3 `plan`, J4 tags | MIS-0006 | T1 |
| MIS-0010 three-way merge | diff3 with git-compatible markers, rej, ours, theirs, unified diff; spike TC-04 | J1 spike recorded, J2 `merge`, J3 differential vs `git merge-file`, J4 `diff` | MIS-0009 | T1 |
| MIS-0011 ownership | managed, regions, seeded, patch, two-way fallback, as a pure function | J1 `ownership`, J2 `outcomes` | MIS-0009, MIS-0010 | T1 |
| MIS-0012 update command | clean tree, questions, `--dry-run`, `--conflict`, `extends`, lock, answers, `check` | J1 `update_cli` (3 OSes), J2 `update_dry_run` | MIS-0011 | T1 |
| MIS-0013 migrations | the six data operations, selection by version, phases, `command` refused | J1 `migrations`, J2 `update_migrations` | MIS-0012 | T1 |
| MIS-0014 check-update | exit codes 0/10/11/2/4, `codebase-check-update/1` JSON, no change | J1 `check_update` | MIS-0009 | T1 |
| MIS-0015 pending update | `state.json`, `--continue`, `--abort`, `--status` | J1 `update_continue`, J2 `update_abort` | MIS-0012 | T1 |
| MIS-0016 agent handoff | `GUIDE.md` as a pure function of the state, `conflicts/`, `--handoff` | J1 `guide` golden (3 OSes), J2 `update_handoff`, J3 base layer points agents to the guide | MIS-0015 | T1 |
| MIS-0017 shop update | the shop from v1.0.0 to v2.0.0: clean, conflicting, agent-resolved | J1 clean, J2 conflicting, J3 scripted agent, J4 exit criteria | MIS-0013, MIS-0014, MIS-0016 | T1 |

### 3.3 INI-0003, first part: own tools

Only the toolchain half of the initiative is cut into missions for now (`design/05`). The engine half (task graph, strict environment, resource broker, workflows, `codebase run`; `design/06` §2, §3, §10, §14) is cut when MIS-0023 is done, because its shape depends on how `exec` builds the environment. Each row is a mission file in `work/missions/`. Real manifests of Node, Bun and the other tools are not in this part: their asset names and checksum files are checked against primary sources in a later mission (`design/05` §3 says they are unverified), the missions below use fixture tools served by a local test server.

| Mission | Objective | Milestones → checks | Depends on | Risk tier |
| --- | --- | --- | --- | --- |
| MIS-0018 tool manifest | the manifest of `design/05` §3 as a typed, validated model, the tiny templating, the eight platform ids, the artifact chosen for a platform | J1 `manifest` (valid and invalid, goldens), J2 `artifact` (all platforms), J3 schema committed and in step | MIS-0014 | T1 |
| MIS-0019 tool lock | `[[tool]]` entries of `codebase.lock` with one sha256 per platform, `verified` methods, TOFU visible, `--frozen` | J1 `tool_lock` (round trip, byte-identical), J2 `frozen`, J3 the lock of a repository without tools does not change | MIS-0018 | T1 |
| MIS-0020 fetch and verify | download over HTTPS, sha256 against the lock, `sha256sum` checksum files, safe extraction (`design/07` §6) | J1 `fetch` (local server), J2 `extract` (hostile archives), J3 a changed byte stream fails | MIS-0019 | T2 |
| MIS-0021 store and install | `$CODEBASE_HOME/tools`, atomic install, per-tool file lock, `.downloads`, `--offline` | J1 `install`, J2 `concurrent` (two processes), J3 `offline`, J4 crash leaves only temporary directories | MIS-0020 | T2 |
| MIS-0022 tool and setup commands | `codebase tool add`, `tool outdated`, `setup`, `install --frozen`, the `[toolchain.tools]` of the contract wired to the lock | J1 `tool_cli`, J2 `setup`, J3 exit codes in CI mode | MIS-0021 | T1 |
| MIS-0023 exec and doctor | `codebase exec -- cmd` with a PATH built by Codebase, rustup, uv and `GOTOOLCHAIN` identity, `doctor` | J1 `exec`, J2 `identity`, J3 `doctor` | MIS-0022 | T1 |

### 3.4 INI-0003, second part: the runner

The toolchain half is done (MIS-0018 to MIS-0023). The engine half is cut conservatively: a runner without a cache, one machine, no daemon (DEC-0021) and a machine-wide resource broker (DEC-0023). Workflows (`design/06` §14: matrix, `when` in CEL) are not cut: they are the most speculative part and nothing needs them before `codebase run` works. Each row is a mission file in `work/missions/`; the contracts after the first are written when the one before is done, so that they follow what was built.

| Mission | Objective | Milestones → checks | Depends on | Risk tier |
| --- | --- | --- | --- | --- |
| MIS-0024 write safety | the lock and the contract are written with a temporary file and a rename; `codebase lock` refuses a lock it cannot read instead of erasing its `[[tool]]` entries (NB-0019, NB-0030) | J1 `atomic_write`, J2 `lock_keeps_tools`, J3 the commands of MIS-0022 use it | MIS-0023 | T1 |
| MIS-0025 task plan | the resolved task of `design/06` §2 from the contract (inheritance by `for`, field-by-field merge, `needs` and `^` expansion, cycles reported with provenance), target selection, `codebase plan` printing the graph as JSON and text | J1 `resolve` (goldens), J2 `graph` (cycles, closure), J3 `plan` CLI | MIS-0024 | T1 |
| MIS-0026 run | `codebase run <target>`: scheduler (concurrency, `--continue`, fail-fast), strict environment from `exec`, process groups, timeout and Ctrl-C, logs; no cache | J1 `run` (ordering, failure), J2 `signals`, J3 `strict_env` | MIS-0025 | T2 |
| MIS-0027 resource broker | machine-wide slots by advisory file locks, the `heavy` class, declared memory, the waiting message, wired into `run` | J1 `broker`, J2 `two_processes`, J3 `run_with_slots` | MIS-0026 | T2 |

### 3.5 After INI-0011: workflows as a graph, then the local cache

Decided on 2026-12-04 under the owner's delegation (DEC-0056). Two initiatives, in this order, each a strict chain of large missions written in `work/missions/`:

1. **INI-0012, workflows as a graph** (`work/initiatives/INI-0012-workflows-as-a-graph.md`): steps with `needs` and gates (MIS-0050, DEC-0057), `matrix` and `when` in CEL (MIS-0051, DEC-0058), the run reported as checks (MIS-0052, DEC-0059), the layers and CI using it (MIS-0053). It builds the `design/06` §14 that §3.4 left out, in the form DEC-0057 settles.
2. **INI-0004, the local cache behind a gate**, refreshed: the key and `explain hash` (MIS-0054, DEC-0060), the store and hits (MIS-0055, DEC-0061 to DEC-0063), `--summarize`, `stats`, `gc` and `verify` (MIS-0056), then the corpus and the soak (MIS-0057). The cache ships opt-in before the soak and is on by default only after it (DEC-0064, which supersedes DEC-0024); the table of §2 still reads "corpus clean 8 consecutive weeks → cache on by default", which is the gate of the default.

MIS-0045 stays in INI-0011 (DEC-0056). The remote cache stays INI-0006, after the default.

### 3.6 Repository infrastructure (proposed, not decided)

Proposed on 2026-12-05 at the owner's request, in [16](16-repository-infrastructure-map.md): Codebase absorbs the infrastructure of a repository (hooks, secrets, hygiene, dependency health, later release and forge policy) as rules, tasks, delegates and workflows of the contract. Two planned initiatives, in this order: **INI-0013** git hooks, secret scanning and hygiene ([17](17-git-hooks-and-secrets.md), about 5 to 7 weeks, DEC-0067 to DEC-0069) and **INI-0014** dependency health ([18](18-dependency-health.md), about 4 to 5 weeks, DEC-0070). Their decisions are `proposed`; neither initiative starts before the owner accepts them. They do not displace INI-0006 or INI-0009 unless the owner says so.

## 4. What ships open source when

| Milestone | Public artefact |
| --- | --- |
| INI-0001 done | nothing public yet (name undecided); examples and Codebase's own repository |
| Rename decided | repository public under the final name, Apache-2.0; JSON Schema URL |
| INI-0005 | 0.x releases, installers, docs, Action; layers `base`, `ts`, `rust` |
| INI-0006 | REAPI client, `cache serve` (self-host), observe mode |
| INI-0007 | service (AGPL-3.0 or closed, owners' call) |

Releasing before the rename creates a name users learn and a crate/npm squat problem (13 §N).

## 5. Dogfooding milestones

| Milestone | Repo | What changes there | Proof |
| --- | --- | --- | --- |
| D1 (INI-0001) | Codebase | `codebase check` in its own CI | `dogfood` check |
| D2 (INI-0001) | the shop example | generated by Codebase, violated on purpose, certified | `shop_violations` check |
| D2b (INI-0002) | the shop example | updated from a layer v1.0.0 to v2.0.0: clean, conflicting, resolved by a scripted agent through the handoff guide | `update_shop` checks (MIS-0017) |
| D3 (INI-0009 entry) | the group's own repositories, when the owner chooses | `codebase.toml` added alongside existing tooling; their own missions, decided in their own logs | green for 4 weeks |
| D4 (INI-0009) | the group's other repositories | enrolled; first `fleet update` PRs to all of them | merged PRs |
| D5 (INI-0003) | Forgeron | `.prototools`, `.moon/`, 39 `moon.yml`, lefthook, `pre-push.sh`, `with-check-lock.sh` removed; CI uses `codebase setup` | one month without reverting |
| D6 (INI-0004) | Forgeron + agent worktrees | shared store across `.claude/worktrees/*` | hit rate across worktrees reported by `cache stats` |
| D7 (INI-0007) | Forgeron customers | the `forgeron-tools` layer and bot PRs on a pilot customer repo | pilot |

Forgeron changes are Forgeron missions, decided in Forgeron's DECISIONS.md, not done from Codebase's side.

## 6. Kill criteria and checkpoints

| Checkpoint | Question | Kill / pivot if |
| --- | --- | --- |
| End of INI-0001 | Is the shop example convincing, and does the owner use `check` on a real repository? | the example needs rules the design does not have, or the owner does not adopt `check` on any real repository after 4 weeks: the contract is wrong; stop and redesign before INI-0002 |
| End of INI-0002 | Does the update keep local intent? | the shop's clean update needs a manual step, or the scripted agent cannot finish the conflicting update from the guide alone: fix the update before INI-0009 builds a bot on it |
| End of INI-0003 | Is owning execution still worth it? | Forgeron's CI is slower or flakier with `codebase run` than before, or the runner work exceeded 1.5× estimate: freeze the engine at "runner, no cache" and recommend moon/turbo for caching |
| INI-0004 corpus | Is the cache trustworthy? | DEC-0066 replaced the soak: a false hit on the weekly corpus is a release blocker, fixed by the next mission, and the default goes back to off if the owner asks (fallback: `export moon`/turbo for cache users) |
| 6 months after public beta | Is there a product? | fewer than 10 external repos with `check` in CI and no fleet customer: keep it as the group's internal tool, stop INI-0007 |
| Any time | Turborepo or GitHub ships repo conformance + template sync | re-scope to what remains unique (likely fleet + update across ecosystems) |
| Any time | the owners' portfolio | if Forgeron's roadmap slips because of Codebase, pause Codebase after the current mission (13 §B1) |

## 7. Staffing assumptions

| Team | Plan |
| --- | --- |
| 1 developer (the owner, part-time across five products) | INI-0001, INI-0002 and then INI-0009 only in the first 6 months; engine work only if Forgeron's own milestones are on time. Realistic calendar: INI-0001 in 4–5 months part-time |
| 2 developers | one on certify/update/fleet, one on toolchains/runner; cache starts month 6 |
| 3 developers | as above plus one on CI/remote/service from month 8; one person owns the differential corpus as a standing duty |

Agents do the missions; humans author contracts and checks, score, approve T2, and own the corpus. The process makes this explicit: the checks are written before the work and are not changed by the implementer (`work/README.md`).

## 8. Decisions of this file

1. **Order: certify/scaffold → update (INI-0002) → fleet (INI-0009) → toolchains + uncached runner → local cache (gated) → remote cache/CI → service.**
2. **Tiers are initiatives; milestones are missions with frozen checks; INI-0001's import-rule criterion is amended to "reproduced or certified"** (accepted with the amendment of INI-0001, 2026-11-23).
3. **Nothing public before the rename.**
4. **Explicit kill criteria at each tier, with a fallback that keeps the contract (export to moon/turbo) if the engine fails.**
