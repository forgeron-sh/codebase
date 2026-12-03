# 04. Scaffold and update

`codebase new` and `codebase add` create; `codebase update` keeps what was created in step with the standard. The update is the hard part and the differentiator: Copier and cruft do it without policy [CP1][CR1], GitHub does not do it at all [X68].

## 1. Vocabulary

| Term | Meaning |
| --- | --- |
| **layer** | a directory with `layer.toml`, questions, templates, rules, migrations; e.g. `base`, `ts`, `rust`, `forgeron-tools` |
| **shape** | a named composition of layers plus a directory skeleton (`simple`, `polyglot-monorepo`, `agent-skill`, `cli-tool`, `rust-workspace`) |
| **kind template** | what `codebase add <kind> <name>` renders inside a repo (`add package ui-kit --lang ts`) |
| **policy repo** | a git repository that publishes layers and rules for an org (`bloomery-sh/policy`) |
| **answers** | the values given to questions, stored in `.codebase/answers.toml` |
| **base version** | the resolved commit + tree hash of each layer used, stored in `codebase.lock` |

## 2. Template engine

Facts [X38]: MiniJinja 3.1.0 (2026-11-07), Apache-2.0, by Armin Ronacher (Jinja2's author); Tera 2.4.0, MIT, Tera 2 released; handlebars 6.4.4, MIT.

| | MiniJinja | Tera 2 | Handlebars | Own |
| --- | --- | --- | --- | --- |
| Syntax familiarity | Jinja2 = Copier, cookiecutter, Ansible users | Jinja-like, not identical | logic-less, weak for conditionals | none |
| Dependencies | small, no unsafe claims to check | moderate | moderate | none |
| Undefined variable = error | configurable strict mode | yes | configurable | |
| Sandboxing | no I/O by default; filters are host-defined | similar | similar | |
| Risk | single maintainer (bus factor) | single-maintainer project too | | maintenance |

Decision (DEC-0013): **MiniJinja, strict undefined, no `include` outside the layer, a small set of host filters** (`kebab`, `snake`, `pascal`, `spdx_header`, `toml_quote`, `json_quote`, `semver_major`). Jinja2 familiarity gives Copier users a migration path where their templates mostly render unchanged (Copier uses Jinja2 [CP1]; **unverified** how many Copier-specific extensions templates commonly use). Counter: Tera 2 is equally capable and MIT; the deciding factor is Jinja2 compatibility. technology check TC-03 with preliminary ring `trial` for MiniJinja.

**Determinism is a requirement, not a nicety**: the update algorithm re-renders old versions (§5), so rendering the same layer version with the same answers must produce byte-identical output across Codebase versions. Consequences: no `now()` in templates (the date is an answer captured once: `created = 2026-11-22`), no environment access, sorted map iteration, a pinned MiniJinja minor per Codebase minor with a golden corpus of rendered layers checked in CI. A MiniJinja upgrade that changes output is a breaking change for update, handled by the fallback in §5.4.

## 3. Layer format

```text
bloomery-sh/policy/
  layers/
    base/
      layer.toml
      files/                         rendered into the repo root
        README.md.j2  CONTRIBUTING.md.j2  SECURITY.md.j2  CODE_OF_CONDUCT.md
        LICENSE.j2  CHANGELOG.md  SUPPORT.md.j2  AGENTS.md.j2  CLAUDE.md
        .editorconfig  .gitattributes  .gitignore.j2
        .github/ISSUE_TEMPLATE/{bug,feature}.yml  .github/PULL_REQUEST_TEMPLATE.md
        .github/CODEOWNERS.j2  .github/dependabot.yml.j2  .github/workflows/check.yml.j2
      rules/                         rule dirs with pass/fail fixtures (03 §9)
      migrations/
        v2.0.0/rename-support.toml
    ts/      layer.toml  files/  kinds/package/  kinds/app/  rules/
    rust/    layer.toml  files/  kinds/crate/    rules/
  shapes/
    polyglot-monorepo.toml           layers + skeleton: apps/ packages/ tools/ docs/
```

```toml
# layers/base/layer.toml
name = "base"
version = "3.2.0"                    # informational; the lock pins the commit
requires_codebase = ">=0.9"
schema = 1

[[question]]
id = "project_name"
type = "str"
validate = "^[a-z][a-z0-9-]{1,40}$"
[[question]]
id = "licence"
type = "choice"
choices = ["Apache-2.0", "MIT", "AGPL-3.0-only", "proprietary"]
default = "Apache-2.0"
[[question]]
id = "security_contact"
type = "str"
help = "Where vulnerabilities are reported (a URL or a role address, not a person's name)."
[[question]]
id = "logo"
type = "path?"
help = "SVG shown centred at the top of README.md."

[files."README.md"]
ownership = "seeded"                 # see §7
[files."CLAUDE.md"]
ownership = "managed"
[files.".github/workflows/check.yml"]
ownership = "managed"
when = "ci_provider == 'github'"
```

## 4. Composition semantics

Layers apply in shape order (`base` → language layers → org layers → product layers). For each output path:

| Case | Rule |
| --- | --- |
| path produced by one layer | rendered |
| path produced by two layers, both `managed` | error at layer resolution, unless the later declares `override = true` (then later wins entirely) |
| `.gitignore`, `.gitattributes`, `.editorconfig`, `CODEOWNERS` | **line-set merge**: each layer contributes a block between `# >>> codebase:<layer>` / `# <<< codebase:<layer>` markers; blocks are concatenated in layer order |
| `AGENTS.md` | **section merge**: each layer contributes a marked region; regions written by other tools are foreign and never touched |
| JSON/TOML config co-owned (`package.json` scripts, `Cargo.toml` lints) | **structured patch**: a layer declares `patch = { toml_path = "workspace.lints.clippy", merge = "deep" }`, or several keys of one file with `toml_paths = ["kinds", "ecosystems", "tasks", "workflows"]` (`json_path`, `json_paths` for JSON; exactly one of the four, a key named once and never inside another, MIS-0043); each key is patched in the order written and recorded in the lock (`patches = ["rust:kinds", "rust:ecosystems", ...]`); never a text template of a native manifest |
| directories | union |

The marked-region technique is what lets Codebase and any other tool that writes into `AGENTS.md` share it: Codebase owns the file skeleton and its own regions, and treats the other tool's region as opaque (DEC-0037, withdrawn: no such tool is a dependency today, the rule stays).

## 5. The update algorithm

### 5.1 Inputs

- `A_old` = answers at the last apply (`.codebase/answers.toml`), `L_old` = locked layer commits (`codebase.lock`)
- `A_new` = `A_old` + answers to new questions (asked, or defaults with `--defaults`), `L_new` = target layer commits
- `W` = the working tree (must be clean, like Copier's requirement [X57]; `--allow-dirty` stashes)

### 5.2 Algorithm

```text
update(W, L_old, A_old, L_new):
  require git_clean(W)
  O = render(L_old, A_old)                 # "ours-base": what we generated last time
  verify O against recorded file hashes in answers.toml       # 5.4 if mismatch
  run migrations(L_old → L_new, phase = "before") on W
  N = render(L_new, A_new)                 # "theirs": what we would generate now
  for path in union(O, N, managed paths in W):
      o, n, w = O[path], N[path], W[path]  # any may be absent
      match ownership(path):
        managed  → three_way(o, w, n)
        seeded   → if o absent and w absent: create n; else leave w   (never merged)
        regions  → three_way per region; text outside regions = w
        patch    → reapply structured patch of L_new on w, key by key; conflict if the patched key was edited;
                   a table directly under a patched key that w has and o has not is the owner's: kept whole (MIS-0043),
                   reported in one line when n has it otherwise, and recorded in answers.toml [kept];
                   a recorded table counts as absent from o, so it stays kept while w has it and n's comes
                   back once the owner deletes it, even when n == o (MIS-0047)
  run migrations(L_old → L_new, phase = "after")
  write answers.toml (A_new + new file hashes + [kept]), codebase.lock (L_new)
  run codebase check; report

three_way(o, w, n):
  if w == o:            return n                  # untouched locally: take new
  if n == o:            return w                  # unchanged upstream: keep local
  if w == n:            return w                  # same change on both sides
  if o absent:          return conflict_add(w, n) # both created
  if n absent:          return w == o ? delete : conflict_delete(w)
  if w absent:          return n == o ? absent : conflict_modify_deleted(n)
  return diff3_merge(o, w, n)                     # line-based, histogram diff
```

This is Copier's flow (regenerate old, diff, apply new, migrations before and after [X57]), with two differences: per-file ownership decides *whether* to merge, and the old render is verified against recorded hashes so a silently changed renderer cannot produce a wrong base.

Merge engine: a line-based diff3 with histogram diff. Fonderie's stack names `imara-diff` / `similar` and gix-merge as a reference [I2]; gix's merge (Apache-2.0, part of gitoxide [X69]) gives git-compatible conflict markers. technology check TC-04, preliminary `trial` for gix-merge (consistency with git's markers is what users' editors understand).

### 5.3 Conflict UX

```text
$ codebase update --to base@v3.3.0
Updating 3 layers: base 3.2.0 → 3.3.0, ts 2.1.0 (unchanged), rust 1.3.0 → 1.4.0

  created   SUPPORT.md                         (new in base 3.3.0)
  updated   .github/workflows/check.yml        (no local changes)
  merged    .editorconfig                      (local + upstream, no conflict)
  conflict  CONTRIBUTING.md                    (both changed lines 12–18)
  kept      README.md                          (seeded: yours since creation)
  migrated  .github/SUPPORT → SUPPORT.md       (migration base/3.3.0/move-support)

1 conflict. Resolve the markers in CONTRIBUTING.md, then run `codebase update --continue`.
Undo everything: `codebase update --abort` (restores the tree from the stash codebase-update-1732268400).
```

Options: `--conflict=markers` (default, like Copier's `inline` [X57]), `--conflict=rej` (writes `.rej`), `--conflict=theirs|ours` for managed files in bots. `--dry-run` prints the plan and a unified diff without writing. `codebase update --continue` refuses while markers remain. In bot PRs, conflicts are committed with markers and the PR is marked draft with a checklist (09 §3).

### 5.4 When the old render cannot be reproduced

If `render(L_old, A_old)` does not match the hashes recorded at the last apply (renderer changed, layer history rewritten, answers edited by hand):

1. Try the recorded Codebase version's renderer if cached (not in v1).
2. Fall back to **two-way for managed files**: if `w` equals the recorded hash, take `n`; otherwise conflict with both versions shown. Never guess a base.
3. Print why (`CBK-0412: the base of CONTRIBUTING.md could not be reproduced; recorded 9c1e…, rendered 41ab…`).

Recording the hash of every generated file (not the content) costs a few hundred bytes and is what makes this failure detectable.

### 5.5 `check-update`

```text
$ codebase check-update --json
{"behind": true, "layers": [{"name":"base","current":"3.2.0","latest":"3.3.0","breaking":false}]}
exit 0: up to date · 10: minor/patch available · 11: breaking available · 2: lock invalid
```

Distinct exit codes allow CI policies ("fail when a breaking update is older than 30 days"), the way `cruft check` and `copier check-update` are used in CI [CR1][X57].

### 5.6 Handing a conflict to an agent

The goal: simple by default, able to do complex things. A human resolves a conflict with markers and `--continue`. An agent gets the same job through a **handoff**, so a hard update can be finished by an AI agent without the user explaining anything.

When `update` stops on conflicts it writes `.codebase/update/` (git-ignored) and prints one line: `Hand off to an agent: codebase update --handoff`.

```text
.codebase/update/
  state.json     machine-readable: from/to versions, per-path status, what remains
  GUIDE.md       the brief an agent reads first
  conflicts/     per conflicted file: base (o), yours (w), upstream (n), with the markers in the tree
```

`GUIDE.md` is generated from the same metadata as the plan and contains, in this order:

1. **The goal**: update `base 3.2.0 → 3.3.0`, keep the local intent, end with `codebase check` green.
2. **Per conflicted file**: the path, its ownership, why upstream changed (the layer's changelog entry), what the local side changed (a diff of `o` to `w`), and the exact line ranges in conflict.
3. **Rules of resolution**: never touch `seeded` files; keep local customisations unless upstream's change is a required fix; do not edit `codebase.lock` or `.codebase/answers.toml` by hand.
4. **How to finish**: remove every marker, then run `codebase update --continue`. If it fails, the findings are printed with `fix` text; `codebase update --abort` undoes everything.

Rules of the handoff:

- **Codebase never calls a model itself.** It prepares the brief and verifies the result. The agent is the user's (Claude Code, Codex or another), launched by the user or by the bot, with its own permissions.
- **The agent edits files with its normal tools.** Over MCP, `update_status` (state and remaining conflicts) and `update_conflict <path>` (the three versions) are read-only; there is no write tool (10 §8).
- **The verifier is Codebase, not the agent.** `--continue` refuses while markers remain, re-runs `check` and rejects edits outside the conflicted files unless the guide allowed them. An agent cannot declare itself done.
- **In bot mode** the PR is a draft with the guide attached as a comment; an agent can be asked to resolve it, and the human reviews the diff of `w` against the resolution (the same diff as any PR).
- **Everything stays deterministic around the agent**: the guide is a pure function of `state.json`, so it can be golden-tested.

## 6. Distribution and versioning of layers

| Option | Pros | Cons | Decision |
| --- | --- | --- | --- |
| **git repo + tags** | what Copier uses; no infra; private repos work with existing git auth; diffable | tag mutability; clone cost | **v1** |
| OCI artifacts (ORAS) | immutable digests, registry mirrors in companies, signing with cosign | infra, auth variety | tier 4, for companies that mirror |
| own registry | discovery, stats | infra, a service to run | no |
| crates.io/npm packages | existing CDNs | wrong semantics (layers are not code deps) | no |

Pinning (DEC-0015): `codebase.lock` records, per source, the tag *and* the commit *and* the tree hash of the subdirectory. A moved tag is detected (tree hash mismatch) and refused unless `--accept-moved-tag`. Fetch uses gix with a partial clone of the subdirectory where the server supports it; layers are cached in the machine-wide store by tree hash.

```toml
# codebase.lock (excerpt)
version = 1
[[layer]]
source = "gh:bloomery-sh/policy//layers/base@v3.3.0"
commit = "5a9c0e…"
tree = "b3f1…"
signed_by = "ssh-ed25519 AAAA… release@bloomery"   # when the policy repo signs tags
```

Base versioning: semver per layer. **Major** = a migration exists or a managed file is removed; **minor** = new files, new optional questions, new rules at `warning`; **patch** = text fixes. A new rule enters at `warning` with `becomes_error = "2027-03-01"`, so update does not turn a green repo red overnight (update fatigue, [13](13-forgotten-and-wrong.md) §B5).

## 7. Generated-file ownership

| Ownership | Meaning | On update | Marker in file |
| --- | --- | --- | --- |
| `managed` | Codebase owns the whole file | three-way merge | first-line comment when the format allows: `# Managed by codebase (layer base@3.3.0). Local edits are merged on update.` |
| `regions` | Codebase owns marked regions | three-way per region | `<!-- codebase:begin agents/base -->` … `<!-- codebase:end -->` |
| `seeded` | created once, then the user's | never touched | none |
| `patch` | Codebase owns keys inside a native file | structured re-apply | none (the lock lists the keys) |

Markers are optional and off for files whose format has no comments (JSON) or where a comment would be noise (LICENSE). The authority on ownership is the lock, not the marker: deleting the marker comment does not take a file away from Codebase; declaring `[files."x"] ownership = "seeded"` in `codebase.toml` does.

`check` rule `managed-files-match` (warning): a managed file differs from what the current layer would render, with no update pending. This is Nx's `sync:check` idea [N6], and it is what catches "someone edited the generated CI workflow by hand".

## 8. Migrations

```toml
# migrations/v3.3.0/move-support.toml
id = "move-support"
from = "<3.3.0"
phase = "before"
[[step]]
op = "move"
from = ".github/SUPPORT.md"
to = "SUPPORT.md"
[[step]]
op = "toml_set"
file = "codebase.toml"
path = "agents.aliases"
value = ["CLAUDE.md"]
```

Ops are data (`move`, `delete`, `toml_set`, `json_set`, `replace_regex`, `rename_project`), idempotent, and each ships a before/after fixture. No arbitrary shell commands in migrations by default: Copier allows commands [X57], which makes update a remote-code-execution path from the policy repo. A layer may declare `command` steps only with `trust = "exec"`, which the repo must grant explicitly in `codebase.toml` (`[trust] exec = ["gh:bloomery-sh/policy"]`). Starlark migrations (pure functions over the tree, output = edit list) are the tier-3 answer for complex cases.

## 9. `new` and `add`

```text
$ codebase new acme-tools --shape polyglot-monorepo --layer ts --layer rust
? Licence                         › Apache-2.0
? Security contact                › https://acme.example/security
? Logo (SVG, optional)            › assets/logo.svg
? Commit convention               › conventional
? CI                              › github
Created acme-tools/ from base@3.3.0, ts@2.1.0, rust@1.4.0 (27 files)
  codebase check      ✓ conform (31 rules, 0 waivers)
Next: cd acme-tools && git init && codebase add package core --lang ts
```

- `new` refuses a non-empty directory unless `--into-existing`, which runs the adoption flow (§10).
- `add <kind> <name>` renders the kind template of the layer that owns the kind, registers nothing (kinds are matched by glob, 02 §3.2), and runs the rules for the new project. If the kind requires a mention in `docs/ARCHITECTURE.md`, the kind template carries a fix that inserts the row: the new project is born conformant, which is the AGENTS.md rule in Forgeron made mechanical ("a new app, package or template: a moon.yml, a tsconfig.json..., and the matching entry in docs/ARCHITECTURE.md" [I1]).
- Answers for `new` are recorded; answers for `add` are recorded per project under `[project."path"]` in `answers.toml`, so kind templates can be updated too.

## 10. Adopting an existing repository

Most users will not start from `new`. `codebase init` on an existing repo:

1. Builds the model; proposes kinds from directory patterns and manifests (`apps/*` with `wrangler.jsonc` → `app`).
2. Writes a `codebase.toml` with the proposed kinds, the toolchain pins found (`.prototools`, `.nvmrc`, `rust-toolchain.toml`, `.tool-versions`, `mise.toml`), and `extends` of the chosen layers.
3. Runs `check` and writes **every current finding as a waiver with a 90-day expiry**, owner = the person running init. The repo is green on day one and has a visible, dated debt list. (This is the "baseline" technique of many linters; without it adoption stalls on the first red run.)
4. Records answers by **reverse-matching**: for each managed file of the layers, if the existing file equals a render for some answer values, those values are recorded; otherwise the file is marked `seeded` or `conflict-on-first-update`.
5. Imports from moon (`moon.yml` tasks → `[tasks]`), Copier (`.copier-answers.yml` → answers), repolinter (`repolinter.json` → L1 rules) where present ([10](10-developer-experience.md) §9).

## 11. Decisions of this file

1. **MiniJinja with deterministic rendering and a golden corpus** (DEC-0013, spike TC-03). Counter: a single-maintainer crate. Mitigation: the template surface used is small enough to vendor or replace.
2. **Copier's regenerate-and-merge algorithm, plus per-file ownership and recorded hashes** (DEC-0014). Counter: storing full old renders would avoid re-rendering. Rejected: it bloats repos and the hash is enough to detect the problem.
3. **Layers are git repositories pinned by commit and tree hash; OCI later** (DEC-0015).
4. **Migrations are data; shell steps need explicit trust.** Counter: Copier users rely on command migrations. Answer: they get them behind `trust = "exec"`.
5. **Adoption writes current findings as expiring waivers.** Counter: it can hide problems. Answer: the waiver list is visible in `status` and expires.
6. **Shared files use marked regions so Codebase and any other tool never fight over `AGENTS.md`.**
7. **A conflicted update can be handed to an AI agent through a generated guide; Codebase verifies the result and never calls a model** (DEC-0044). Counter: an agent may resolve conflicts wrongly. Answer: `--continue` re-runs `check`, refuses leftover markers and out-of-scope edits, and the PR diff stays human-reviewed.
