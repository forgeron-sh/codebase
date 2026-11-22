# 16. Hallmark, Jig and Bench

Three tools of the same group, all in design, all Rust, all Apache-2.0 by intent [I3][I4][I5]. They overlap in places. This file decides who owns what, what Hallmark must not duplicate, and how a repository uses the three together.

## 1. What each one is about

| | Jig | Bench | Hallmark |
| --- | --- | --- | --- |
| Object | the **work**: decisions, initiatives, missions, checks, skills, findings, patterns, rules [I3] | the **technologies**: needs, technologies, spikes, verdicts with rings [I4] | the **repository**: kinds, projects, edges, files, licences, toolchains, tasks |
| Lints | a graph of entities (content, state, env levels) [I3] | its entity types and verdict rules (B-01…B-08) [I4] | the workspace (03) |
| State | events in `refs/jig/*` [I3] | through Jig [I4] | none in git; caches on the machine; fleet reports |
| Writes into other repos | no (Fonderie later) | never [I4] | `update` PRs, by design |
| Reads manifests | yes: components are computed from manifests; rule A-01 maps packages to `tech` decisions [I3] | yes: `bench scan` maps packages to technologies across products [I4] | yes: the whole model is built from them (03 §2) |

## 2. Overlaps, and the decision for each

| Overlap | Today | Decision |
| --- | --- | --- |
| **Manifest reading** (three readers) | Jig computes components from `Cargo.toml`/`package.json`; Bench maps packages from manifests; Hallmark builds its model from them | **One reader**: `hallmark-model` + `hallmark-ecosystems` published as pure crates, and `hallmark workspace --json` as the stable interface (DEC-0038). Jig and Bench may depend on the crates or read the JSON. They are not *required* to: Jig must keep working in repos without Hallmark, so it can keep a minimal reader; but two full readers in the group is waste |
| **Task/check definitions** | `checks.toml` in Assay's format in Fonderie, Jig, Bench [I2]–[I4] | Hallmark uses the same vocabulary and reads `checks.toml` as tasks of kind `check` (DEC-0008). Hallmark never invents a second format for the same thing |
| **Running checks** | Assay runs them in sandboxes; Jig's `mission verify` runs them in a fresh worktree with a scrubbed environment [I2][I3] | Hallmark's engine can be the local runner Jig calls when present (`jig mission verify --runner hallmark`), recording `isolation = "local"` as Jig already does for local runs [I3]. Jig keeps a minimal runner for repos without Hallmark. The key spec is shared (13 I1, DEC-0043) |
| **Licence checks** | Jig A-02 denies licences per `[licences]`; Fonderie uses cargo-deny; Forgeron a script [I1]–[I3] | Hallmark checks *outbound* licences (folders, manifests' `license`); *inbound* (dependencies) stays with Jig A-02 / cargo-deny / ecosystem tools via delegate rules. Hallmark does not ship a third dependency-licence scanner |
| **"Every package is covered"** | Jig A-01: every manifest package is covered by a `tech` decision [I3]; Bench B-07: packages that map to no technology [I4] | Not Hallmark's job. Hallmark's model feeds them the package list |
| **AGENTS.md** | Jig's `jig brief` writes a digest between markers [I3]; Hallmark's base layer generates AGENTS.md | Marked regions (04 §4, DEC-0037): Hallmark owns the skeleton and its regions; Jig's region is opaque to Hallmark's update and lint |
| **Git hooks** | Jig installs a pre-commit hook running `jig check` and agent hooks [I3]; Forgeron uses lefthook [I1] | Hallmark's `[hooks]` dispatcher chains entries (02 §3.11); `jig init` adds `jig check` to `[hooks] pre-commit` when `hallmark.toml` exists, instead of writing `.git/hooks/pre-commit` itself. Agent hooks (Claude Code / Codex `PreToolUse`, `Stop`) stay entirely Jig's |
| **Product repo list** | Bench's `[products]` lists repo paths [I4]; Hallmark's fleet lists repos | One list, in the org policy repo (`fleet.toml`), read by `hallmark status --org` and by `bench scan`. Bench's config can point to it |
| **Rules with fixes** | Jig: "every check failure says how to fix" [I3]; Hallmark: every finding has a fix | same standard; no shared code needed |
| **Self-tests of rules** | Jig: a corpus of broken graphs per coverage rule [I3]; Hallmark: pass/fail fixtures per rule (03 §9) | same discipline; separate corpora |
| **Content-addressed storage** | Fonderie's Lode (BLAKE3) [I2]; Jig's store in git refs; Hallmark's CAS (SHA-256) | separate on purpose: different trust and lifetime. Revisit only if Hallmark runs inside Fonderie (DEC-0022 trigger) |

## 3. What Hallmark must not duplicate

1. Jig's entity graph, lifecycle and state store. Hallmark never reads or writes `refs/jig/*`, never interprets mission states, never decides who may approve.
2. Bench's technology catalogue, rings and verdicts. Hallmark does not say whether a technology is adopted.
3. Jig's coverage rules (G-, D-, M-, S-, A-, F-) and Bench's (B-). Hallmark runs `jig check` as a **delegate rule** in repos that have the `jig` layer, exactly as it runs dependency-cruiser.
4. Assay's sandboxed, evidence-producing execution at Fonderie's scale.

## 4. Jig and Bench as known kinds and layers in Hallmark

### 4.1 The `jig` layer

```text
layers/jig/
  layer.toml
  files/
    .jig/config.toml.j2        project name, roots, store backend git-refs, authority origin, models, risk, licences
    .jig/vision.md.j2          seeded
    .jig/decisions/.keep  .jig/initiatives/.keep  .jig/missions/.keep  .jig/findings/.keep  .jig/skills/.keep
    checks.toml.j2             header comment in Assay's format, no checks
  rules/
    jig-layout/                .jig/config.toml and vision.md exist; checks.toml exists at the root
    jig-check/                 delegate: `jig check` (content level only, so it fits pre-commit [I3])
    checks-are-protected/      every check with a `protected` list points to existing paths (warning until MIS ready)
    refs-fetched-in-ci/        the CI workflow fetches refs/jig/* (Jig's CI requirement [I3])
```

```toml
# layers/jig/layer.toml (excerpt)
name = "jig"
[[question]]
id = "jig_authority"
type = "str"
default = "origin"
[files.".jig/config.toml"]
ownership = "seeded"         # Jig owns it after creation
[files."checks.toml"]
ownership = "seeded"         # written by mission authors only, never regenerated (Jig: never edited during a mission [I3])
[kinds.jig-content]
paths = [".jig"]
outside_projects = true      # not a project, a known folder: no README required, no licence root
```

`hallmark new my-tool --layer rust --layer jig` produces a Jig-ready repository with the same files the group keeps by hand in Jig, Bench and Hallmark today [I3][I4][I5]. `checks.toml` and `.jig/` are `seeded`, never `managed`: Hallmark's update must not touch files Jig's hooks forbid agents to write [I3].

### 4.2 The `bench` layer (on top of `jig`)

Adds `.jig/needs/`, `.jig/technologies/`, `.jig/spikes/`, `spikes/`, and the `.jig/schema.toml` extension once Jig accepts repository-declared types (jig DEC-0024, proposed [I3]). Delegate rule: `bench check` when the CLI exists.

### 4.3 Kinds in Hallmark's model

| Path | Kind | Notes |
| --- | --- | --- |
| `.jig/` | `jig-content` | known folder; excluded from project discovery |
| `checks.toml` | task source | read into tasks of kind `check`; `holdout = true` checks are declared but never run by Hallmark [I3] |
| `spikes/SPK-*` | `spike` | outside the Cargo workspace, like Fonderie's `spikes/` [I2]; rule: not a workspace member |
| `missions/` (Fonderie legacy) | `jig-legacy` | until Jig's importer migrates it [I3] |

## 5. How a group repository uses the three

```text
hallmark.toml            extends base + rust + jig   → hallmark check (workspace) runs `jig check` as a delegate
.jig/                    decisions incl. tech decisions citing bench:DEC-… verdicts
checks.toml              mission checks, read by Hallmark as tasks, frozen by Jig at ready
```

Flows:

- **New technology in Hallmark's own repo**: a crate is added to `Cargo.toml` → Jig A-01 fails (no `tech` decision covers it) [I3] → a `tech` decision is proposed citing a Bench verdict, or the small-utility exemption → Hallmark's `check` has nothing to say about it (not its concern) except licences via the delegate.
- **Bench scan**: reads `hallmark workspace --json` of each product (fast, exact, no second parser), maps `externals` to technologies [I4].
- **Mission verification**: `jig mission verify MIS-0003 J2` → Jig checks out the frozen tree, scrubs env, and runs the check through Hallmark's runner when present (toolchains pinned by the lock, strict env), recording the result as a Jig event [I3].

## 6. Dependencies between the projects

```text
hallmark-contract, hallmark-model (pure crates)   ← may be used by jig-cli and bench-cli (optional)
jig-model (pure)                                   ← not used by Hallmark (Hallmark runs `jig` as a process)
Hallmark binary  ──runs──►  jig check, bench check  (delegate rules, optional)
Jig binary       ──runs──►  hallmark run            (optional runner)
```

No crate cycle; no tool requires another to work. This respects Bench's own principle ("products cite Bench; Bench reads products; neither blocks the other" [I4]) and Hallmark's ("certifies, never blocks a repo that does not use it").

## 7. Decisions of this file

1. **One manifest reader for the group, published from Hallmark as pure crates and as JSON; optional for Jig and Bench** (DEC-0038).
2. **`checks.toml` is a Hallmark task source; Hallmark never defines a competing check format** (DEC-0008).
3. **Hallmark runs `jig check` and `bench check` as delegate rules; it never reads Jig's state.**
4. **Inbound licence compliance stays with Jig A-02 and ecosystem tools; Hallmark checks outbound licences.**
5. **AGENTS.md regions and a single hook dispatcher, so Jig and Hallmark never overwrite each other** (DEC-0037).
6. **`jig` and `bench` layers make `hallmark new` produce Jig-ready repositories; their files are `seeded`, never `managed`.**
7. **One fleet list in the org policy repo, read by Hallmark and Bench.**

Strongest counter-argument: coupling three unbuilt tools increases the chance that none ships. Mitigation: every integration above is optional and one-directional at runtime; Hallmark INI-0001 needs none of it except the `jig` layer, which is just files.
