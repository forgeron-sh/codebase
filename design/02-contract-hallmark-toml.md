# 02. The contract: `hallmark.toml`

The contract is the one stable thing in Hallmark. Commands, engines, rule languages and services can change; a repository that wrote a valid `hallmark.toml` for schema 1 must keep working. This file proposes the schema, shows it on Forgeron and Fonderie, and decides how it relates to the files a repository already has.

Decisions referenced here are in [14-decisions-log.md](14-decisions-log.md). Sources are numbered in [sources.md](sources.md).

## 1. Design principles

1. **Read, do not duplicate.** Every fact a native file already states (a crate's name, a package's dependencies, a workspace's members, a Rust toolchain channel) is read from that file. `hallmark.toml` states only what no native file can say: the kind of a project, rules between kinds, licences per folder, cross-ecosystem edges, tasks, policy. This is the Dagger lesson from the landscape research (§10, "read native config instead of a new DSL") and the turbo .NET lesson in reverse (turbo makes users keep two dependency lists in sync by hand [T14]). Decision DEC-0007.
2. **Roles, not languages.** A project has a `kind` (app, package, tool, template, doc, crate-set...). Its language is a property detected from its manifest, not a folder.
3. **Kinds are declared once, by glob.** No per-project file is required. A project gets a `[project."path"]` entry only to override.
4. **Tasks speak Assay's vocabulary.** `run`, `inputs`, `needs`, `env`, `timeout`, `network`, `protected` are the field names Fonderie's Assay and Jig's `checks.toml` already use [I2][I3]. A `checks.toml` at the root is read as a task source. A fourth task format (after moon.yml, checks.toml and package.json scripts) would be a mistake. Decision DEC-0008.
5. **Everything that affects a cache key is in the contract or in a file the contract names.** Inputs, outputs, env, toolchain, dependencies. Execution can come later without a schema break.
6. **Unknown keys are errors, with a suggestion.** A typo in a policy file that silently disables a rule is the worst failure mode of a conformance tool.
7. **Versioned by an integer, migrated by the tool.** `schema = 1`. Hallmark N reads schemas N and N-1; `hallmark migrate` rewrites the file.

## 2. File layout in a repository

```text
hallmark.toml            the contract (committed)
hallmark.lock            resolved policy, layers and toolchains, with digests (committed)
.hallmark/
  answers.toml           scaffold answers and the base version applied (committed)
  waivers.toml           optional; waivers can also live inline in hallmark.toml (committed)
  cache/                 never committed (and never used: the store is machine-wide, see 06)
checks.toml              optional; Jig/Assay checks, read as tasks of kind "check"
```

`.hallmark/answers.toml` is separate from `hallmark.toml` because it is written by `new`/`update`, not by people, and a merge conflict in it should not touch the contract.

## 3. The schema, section by section

Versions of third-party tools in the examples below (gitleaks, cargo-nextest, cargo-deny, binaryen, wasm-bindgen, Python) are illustrative placeholders, not checked releases. Node 24.21.0, Bun 1.4.3 and Rust 1.93.0 are the pins Forgeron and Fonderie actually carry [I1][I2].

### 3.1 Header

```toml
schema = 1                                   # integer; required
name = "forgeron"                            # repository name used in reports; defaults to the git remote's
extends = ["gh:bloomery-sh/policy//base@v3"] # org policy and layers, resolved into hallmark.lock
shape = "polyglot-monorepo"                  # one of the shapes the extended layers define
```

`extends` takes sources of the forms `gh:<owner>/<repo>[//<subdir>]@<ref>`, `git:<url>[//<subdir>]@<ref>` and `path:<dir>` (tests, local development). The lock records the commit and the tree hash. See [04](04-scaffold-and-update.md) §6.

### 3.2 Kinds

```toml
[kinds.app]
description = "Deployable. Never imported by another project."
paths = ["apps/*"]
requires = ["README.md", "moon.yml?"]      # "?" = optional, checked only if a rule says so
licence = "AGPL-3.0-only"                  # default licence of this kind (overridable per folder)
tags = ["deployable"]

[kinds.package]
description = "Library, any language."
paths = ["packages/*"]
requires = ["README.md", "LICENSE?"]
licence = "Apache-2.0"

[kinds.template]
paths = ["templates/*"]
requires = ["forgeron.config.ts", "tests/*.test.ts"]   # glob = "at least one match"

[kinds.crate-set]
description = "A Cargo workspace treated as one project of the monorepo."
paths = ["crates"]
language = "rust"
```

A path may match at most one kind; overlapping globs are a contract error (HMK-0103) listing both kinds. A directory that has a recognised manifest (`package.json`, `Cargo.toml`, `pyproject.toml`, `go.mod`) but matches no kind is reported as "unclassified" (warning by default, error when `[policy] classify = "all"`).

### 3.3 Projects (overrides only)

```toml
[project."packages/runtime"]
tags = ["neutral", "workers"]               # adds to the kind's tags
licence = "Apache-2.0"

[project."packages/blueprint"]
depends_on = ["crates:fg-blueprint"]        # a cross-ecosystem edge no manifest can state
```

A project's identity is its path relative to the root (`packages/runtime`). Each ecosystem also gives it an alias (`npm:@forgeron/runtime`, `cargo:fg-blueprint`, `py:mylib`, `go:example.com/mod`). Ids in rules may use either. `crates:fg-blueprint` above means "the member `fg-blueprint` of project `crates`", because Fonderie-style crate sets are one project with members (see 3.9).

### 3.4 Edges and dependency rules

```toml
[[deps.rule]]
id = "apps-are-leaves"
deny = { from = "kind:*", to = "kind:app" }
message = "An app is deployed, never imported. Move shared code to packages/."

[[deps.rule]]
id = "templates-public-api-only"
allow_only = { from = "kind:template", to = ["npm:@forgeron/sdk", "npm:@forgeron/ui", "tag:connector"] }

[[deps.rule]]
id = "permissions-is-a-leaf"
deny = { from = "npm:@forgeron/permissions", to = "kind:package" }
```

These rules apply to **project edges**: from manifests plus `depends_on`. They are not import rules inside a package (see [03](03-workspace-model-and-lint.md) §5 and DEC-0012). On Forgeron, five of the thirty-odd dependency-cruiser rules are project-level; the rest are folder-level rules inside one package (`blueprint-core-is-framework-free`, `registry-door-is-index`...) and stay with dependency-cruiser [I1].

### 3.5 Licences

```toml
[licences]
default = "Apache-2.0"                         # SPDX expression
file = "LICENSE"                               # the text expected at each licence root

[[licences.override]]
paths = ["apps/gateway", "apps/console"]
licence = "AGPL-3.0-only"
requires = ["LICENSE"]                         # each override root carries its own text

[licences.dependencies]                        # inbound: who checks third-party licences
delegate = "task:licences"                     # Forgeron: scripts/licenses.ts; Fonderie: cargo deny
```

Hallmark checks outbound licences itself (manifest `license` fields, LICENSE files, SPDX headers if required). Inbound (third-party) licence compliance is delegated to the ecosystem tool through a task, because cargo-deny [X69], Forgeron's own script [I1] and Jig's A-02 rule [I3] already do it. See [16](16-jig-bench-integration.md).

### 3.6 Toolchains

```toml
[toolchain]
node = "24.21.0"
bun = "1.4.3"
rust = { from = "rust-toolchain.toml" }        # read, never duplicated; installed by rustup
go = { from = "go.mod" }                       # `toolchain` directive; Go downloads itself
python = { manager = "uv", version = "3.13.5" }

[toolchain.tools]                              # standalone binaries described as data (05)
gitleaks = "8.30.1"
wasm-bindgen = { version = "0.2.105", source = "cargo-binstall:wasm-bindgen-cli" }
```

Values are exact versions. Ranges are refused here (they belong in native manifests, if anywhere). `from` tells Hallmark to read a native pin and check it is exact.

### 3.7 Environment

```toml
[env]
mode = "strict"                                # default; "loose" must be justified in a waiver
pass = ["HOME", "PATH", "TERM", "CI"]          # passed, not hashed (logged in --summarize)
hashed = ["NODE_ENV"]                          # passed and part of every task key
files = [".env.example"]                       # never ".env": secrets are never inputs
```

### 3.8 Tasks

```toml
[tasks.typecheck]                              # inherited by every project matching `for`
for = "lang:typescript"
run = "tsc --noEmit"
inputs = ["src/**", "tsconfig.json", "*.config.ts", "^:outputs"]  # ^ = dependency projects
outputs = []
timeout = "5m"

[tasks.test]
for = "kind:package & lang:typescript"
run = "vitest run --maxWorkers={{ resources.cpus | min(4) }}"
needs = ["typecheck"]
inputs = ["src/**", "test/**", "vitest.config.ts"]
resources = { memory = "2GiB", class = "heavy" }

[project."crates".tasks.test]
run = "cargo nextest run --workspace --locked"
inputs = ["/crates/**", "/Cargo.toml", "/Cargo.lock", "/rust-toolchain.toml"]
cache = false                                  # cargo has its own incremental cache

[workflows.check]                              # what `hallmark run check` runs, as a graph
steps = ["hallmark:check", "lint", "format-check", "typecheck", "test", "licences"]
```

Field semantics:

| Field | Meaning | Hashed |
| --- | --- | --- |
| `run` | command line, run by Hallmark's own shell-less parser (argv split, `&&` chains, env prefix); `script` for real shell | yes |
| `for` | selector of the projects that inherit it: `kind:`, `lang:`, `tag:`, `path:`, combined with `&`, `|`, `!` | no (selection) |
| `inputs` | globs relative to the project; `/` = repo root; `^:outputs` = outputs of dependency projects' same task; `@file:` = a named file set | yes (content) |
| `outputs` | globs captured and restored | yes (declaration) |
| `needs` | other tasks of the same project, or `project#task` | yes (their keys) |
| `env` | per-task additions to `[env]` | yes |
| `timeout`, `retries` | | no |
| `network` | `"none"` or `"any"` (enforced only under the Linux sandbox; recorded otherwise) | yes |
| `protected` | paths restored before the run (Assay semantics) | yes |
| `resources` | `{cpus, memory, class}` for the scheduler (06 §10) | no |
| `persistent` | long-running (dev servers); never cached, never a dependency except via `ready_when` | no |
| `cache` | `true` (default when `outputs` or `inputs` is set), `false` | no |

A task with no `inputs` is never cached. This is Assay's rule [I2] and the opposite of Turborepo's "all git-tracked files" default [T3]: the default that fails safe is a cache miss, not a stale hit.

### 3.9 Ecosystem workspaces

```toml
[ecosystems.cargo]
workspaces = ["Cargo.toml"]                    # read members from here
exact_versions = "apps-only"                   # see DEC-0032
[ecosystems.npm]
manager = "bun"
workspaces = ["package.json"]
exact_versions = "all"
```

Hallmark reads `package.json#workspaces`, `Cargo.toml [workspace] members`, `go.work`, `[tool.uv.workspace]` in `pyproject.toml`. A Cargo workspace may be one project (Forgeron's `crates`, Fonderie's whole repo) or one project per member (`projects = "members"`).

### 3.10 Rules, policy, waivers

```toml
[policy]
severity_default = "error"
classify = "all"

[[rule]]                                        # level 1: declarative
id = "documented-in-architecture"
for = "kind:app | kind:package | kind:template"
require_mention = { file = "docs/ARCHITECTURE.md", of = "project.path" }
severity = "error"
fix = "Add a line for `{{ project.path }}` under the matching section of docs/ARCHITECTURE.md."

[[rule]]                                        # level 2: CEL expression
id = "runtime-is-neutral-by-tag"
for = "tag:neutral"
expr = "project.deps.all(d, !d.startsWith('npm:node:'))"

[[rule]]                                        # delegate: an external tool owns the rule
id = "import-rules"
delegate = { task = "deps", selftest = "deps:selftest" }

[[waiver]]
rule = "documented-in-architecture"
project = "packages/playground"
reason = "Throwaway package, removed with the editors' v2."
expires = "2027-01-31"                          # required; max 90 days unless policy allows more
owner = "@elydelva"
```

Rule semantics and the three levels are in [03](03-workspace-model-and-lint.md).

### 3.11 Hooks, agents, CI

```toml
[hooks]                                         # one dispatcher in .git/hooks, chains entries
pre-commit = ["hallmark check --staged", "jig check"]
commit-msg = ["hallmark commit-msg"]            # Conventional Commits, built in
pre-push  = ["hallmark run check --affected"]

[agents]
instructions = "AGENTS.md"                      # single source
aliases = ["CLAUDE.md"]                         # files containing "@AGENTS.md" (DEC-0031)

[ci]
provider = "github"
required_check = "check"                        # the job name that gates merges
```

## 4. Worked example: Forgeron

Today Forgeron's shape lives in `.prototools`, `.moon/*.yml`, 39 `moon.yml` files, `.dependency-cruiser.cjs`, `lefthook.yml`, `commitlint.config.js`, `release-please-config.json`, `knip.json` and eight check scripts [I1]. Of the 39 `moon.yml`, most contain only `language: typescript` [I1]: data a manifest already implies.

```toml
schema = 1
name = "forgeron"
extends = ["gh:bloomery-sh/policy//base@v1", "gh:bloomery-sh/policy//ts@v1", "gh:bloomery-sh/policy//rust@v1"]
shape = "polyglot-monorepo"

[kinds.app]
paths = ["apps/*"]
requires = ["README.md", "wrangler.jsonc?"]
[kinds.package]
paths = ["packages/*"]
requires = ["README.md", "tsconfig.json"]
[kinds.template]
paths = ["templates/*"]
requires = ["forgeron.config.ts", "tests/*.test.ts", "tsconfig.json"]    # replaces scripts/check-templates.ts
[kinds.crate-set]
paths = ["crates"]

[ecosystems.npm]
manager = "bun"
exact_versions = "all"
[ecosystems.cargo]
exact_versions = "none"          # Forgeron's crates are not published; Cargo.lock is the pin

[licences]
default = "Apache-2.0"
[[licences.override]]
paths = ["apps/gateway"]
licence = "AGPL-3.0-only"        # D-085 [I1]
[licences.dependencies]
delegate = "task:licences"

[toolchain]
node = "24.21.0"
bun = "1.4.3"
rust = { from = "rust-toolchain.toml" }
[toolchain.tools]
wasm-bindgen = { from = "Cargo.lock:wasm-bindgen" }   # the CLI must match the crate (crates/moon.yml note)
binaryen = "125"

[project."packages/blueprint"]
depends_on = ["crates:fg-blueprint"]  # packages/blueprint/wasm is built from crates/ (committed output)

[[deps.rule]]
id = "packages-do-not-import-apps"
deny = { from = "kind:package | kind:template", to = "kind:app" }
[[deps.rule]]
id = "apps-do-not-import-each-other"
deny = { from = "kind:app", to = "kind:app" }
[[deps.rule]]
id = "templates-use-public-sdk-only"
deny = { from = "kind:template", to = ["npm:@forgeron/runtime", "npm:@forgeron/compiler", "npm:@forgeron/manifest"] }

[[rule]]
id = "import-rules"
delegate = { task = "deps", selftest = "deps-selftest" }  # dependency-cruiser keeps the 30 folder-level rules
[[rule]]
id = "neutral-entry-points"
delegate = { task = "neutral" }                           # scripts/check-neutral.ts, until an import graph exists

[tasks.typecheck]
for = "lang:typescript"
run = "tsc --noEmit"
inputs = ["src/**", "tsconfig.json", "*.config.ts"]
[project."templates/*".tasks.typecheck]
script = "bun ../../scripts/build-tool.ts . && tsc --noEmit"
inputs = ["forgeron.config.ts", "db/**", "actions/**", "events/**", "tests/**", "tsconfig.json",
          "/packages/sdk/src/**", "/packages/compiler/src/**"]
[tasks.deps]
for = "path:."
run = "depcruise apps packages templates --config .dependency-cruiser.cjs"
inputs = ["/apps/**", "/packages/**", "/templates/**", "/.dependency-cruiser.cjs"]
[tasks.deps-selftest]
for = "path:."
run = "bun scripts/deps-selftest.ts"
[tasks.test]
for = "path:."
run = "vitest run --maxWorkers=4"
resources = { memory = "6GiB", class = "heavy" }       # replaces with-check-lock.sh (06 §10)

[workflows.check]
steps = ["hallmark:check", "lint", "format-check", "typecheck", "knip", "deps", "deps-selftest",
         "neutral", "effects", "tokens-check", "test", "licences"]

[hooks]
commit-msg = ["hallmark commit-msg"]
pre-push = ["hallmark run check --skip-if-only 'docs/**,**/*.md'"]   # replaces scripts/pre-push.sh

[agents]
instructions = "AGENTS.md"
aliases = ["CLAUDE.md"]
```

What disappears from Forgeron when this lands: `.prototools`, `.moon/`, 39 `moon.yml`, `scripts/check-templates.ts`, `scripts/pre-push.sh`, `scripts/with-check-lock.sh`, `lefthook.yml`, `commitlint.config.js` (≈ 45 files). What stays: `package.json` and `Cargo.toml` (native), `.dependency-cruiser.cjs` and its self-test (code-level rules), the licence script (until a TS licence rule exists), `release-please-config.json` (release is not Hallmark's job, [13](13-forgotten-and-wrong.md) §R).

Also found while writing this: `.github/actions/setup/action.yml` repeats `bun-version: 1.4.3` and `node-version: 24.21.0` from `.prototools` [I1]. Two pins of one fact: the first rule Hallmark's base layer should carry is "CI reads toolchains from the contract" (`hallmark setup` in CI, [08](08-remote-cache-and-ci.md) §6).

## 5. Worked example: Fonderie

Fonderie is a Cargo workspace (`crates/*`, `xtask`), with strict lints in `Cargo.toml` and `clippy.toml`, architecture bans in `deny.toml`, a `cargo xtask check` that runs five gates, a `lint-selftest`, and `tools/missions-lint` [I2]. It has no README at the root, no CONTRIBUTING, no SECURITY, no `.editorconfig`, no CI on a hosted service (deliberately out of scope in M-0001) [I2].

```toml
schema = 1
name = "fonderie"
extends = ["gh:bloomery-sh/policy//base@v1", "gh:bloomery-sh/policy//rust@v1", "gh:bloomery-sh/policy//jig@v1"]
shape = "rust-workspace"

[ecosystems.cargo]
projects = "members"                    # one project per crate
exact_versions = "none"                 # caret requirements in Cargo.toml, Cargo.lock committed

[kinds.tool-crate]
paths = ["crates/fonderie-*"]
requires = ["Cargo.toml"]
[kinds.binary]
paths = ["crates/fonderie"]
[kinds.xtask]
paths = ["xtask", "tools/*"]
[kinds.spike]
paths = ["spikes/*"]
outside_workspace = true                # must NOT be a workspace member (AGENTS.md "outside the workspace")

[[deps.rule]]
id = "contracts-is-a-leaf"
deny = { from = "cargo:fonderie-contracts", to = "kind:tool-crate" }
[[deps.rule]]
id = "nothing-depends-on-the-binary"
deny = { from = "kind:*", to = "kind:binary" }
[[rule]]
id = "crate-bans"
delegate = { task = "deny", selftest = "lint-selftest" }   # deny.toml wrappers stay authoritative

[[rule]]
id = "workspace-lints-inherited"
for = "lang:rust & !kind:spike"
expr = "manifest.cargo.lints.workspace == true"
fix = "Add `[lints]\\nworkspace = true` to {{ project.path }}/Cargo.toml."

[[rule]]
id = "no-gpl-in-graph"
delegate = { task = "deny" }

[toolchain]
rust = { from = "rust-toolchain.toml" }
[toolchain.tools]
cargo-nextest = "0.9.110"
cargo-deny = "0.18.9"

[tasks.check]
for = "path:."
run = "cargo xtask check"               # Fonderie keeps its xtask; Hallmark certifies, it does not replace
cache = false
```

Two findings from this example:

- **Fonderie's `deny.toml` already expresses project-level dependency rules** (`bans.deny` with `wrappers`) [I2]. Hallmark's `deps.rule` duplicates them. The decision is to keep `deny.toml` as the enforcement for Rust and let Hallmark *read* it for the fleet view, or generate it. I recommend reading, not generating, in v1 (generation is a second source of truth that people will edit anyway).
- **The value of Hallmark on Fonderie is the base layer and fleet status, not the engine.** Cargo already caches; xtask already orders gates. Execution features bring nothing here today. This is evidence for the ordering in [12](12-roadmap.md).

## 6. Inheritance: org policy > repository > project

```text
bloomery-sh/policy (repo)            the org layer: kinds, rules, locked keys
  base/  ts/  rust/  jig/  python/  go/   layers, each a directory with layer.toml + templates
      │  extends (pinned in hallmark.lock)
      ▼
repo hallmark.toml                   adds kinds, overrides non-locked keys, adds rules, waivers
      │  for = selectors, [project."x"]
      ▼
project                              effective values
```

Merge semantics, applied in order of `extends` then the repo file:

| Value type | Merge |
| --- | --- |
| scalar | later wins, unless the earlier layer marked it `locked` |
| table | deep merge by key |
| array of ids (`[[rule]]`, `[[deps.rule]]`) | merged by `id`; same id = override (forbidden if locked) |
| plain array (`requires`, `pass`) | concatenated, deduplicated; `"!x"` removes `x` (forbidden if locked) |
| rule severity | may be raised by a later layer, lowered only if not `locked` |

```toml
# in bloomery-sh/policy//base/layer.toml
[[rule]]
id = "no-secrets"
delegate = { task = "secrets" }
locked = true          # a repo cannot remove, waive or downgrade it
```

`hallmark explain --config tasks.test@packages/sdk` prints the effective value and which layer set each field. This is moon's `inheritedBy` idea with explicit provenance [M8], plus safe-settings' most-specific-wins hierarchy [SS1].

## 7. Versioning and migration of the schema itself

- `schema` is an integer. A new optional field does not bump it. A removed field, a renamed field or a changed default bumps it.
- Hallmark version X supports `schema ∈ {N, N-1}` and prints a deprecation with the migration command for N-1.
- `hallmark migrate` is a deterministic, idempotent rewrite with a test corpus: each migration ships `before.toml`, `after.toml` and a round-trip test. It preserves comments (use `toml_edit`, not `toml` serialisation).
- Layers declare `requires_hallmark = ">=0.7"` and `schema = 1`. A repo whose binary is too old gets a clear error with the install command, not a parse error.
- Cache keys include `key_schema` (see [06](06-engine.md) §4), independent of the contract schema.

## 8. Validation, JSON Schema and editor support

- The schema is defined once in Rust types (`serde` + `schemars`, already in Fonderie's stack [I2]) and exported as JSON Schema 2020-12 at `https://<domain>/schema/hallmark-1.json`, versioned, never edited after publication.
- Taplo and the Even Better TOML VS Code extension read a `#:schema` directive or a SchemaStore catalogue entry (from background knowledge, **unverified** in this session). Publish to SchemaStore once the name is final ([13](13-forgotten-and-wrong.md) §N).
- JSON Schema cannot express cross-field rules (overlapping kinds, a `depends_on` to a missing project). Those are reported by `hallmark check --contract`, which runs in under 50 ms on Forgeron's size because it reads no source file.
- `hallmark lsp` (tier 2, [10](10-developer-experience.md) §7): diagnostics from `check --contract`, completion of project ids, kinds, tags and task names, hover showing the effective value and its provenance. The JSON Schema gets 70 % of the value for 5 % of the cost; the LSP is for the cross-file part.

## 9. When the contract and native files disagree

| Disagreement | Behaviour |
| --- | --- |
| `depends_on` declared but manifest says nothing | allowed only across ecosystems; same-ecosystem declared edges are errors (HMK-0211: "declare this in package.json") |
| manifest has an edge to a project the rules forbid | rule violation, reported on the manifest line (SARIF location points into `package.json`) |
| `[toolchain] node` ≠ `package.json#engines` or `.nvmrc` | error with autofix that rewrites the native file from the contract |
| `rust = { from = ... }` but no `rust-toolchain.toml` | error; autofix creates it |
| a native workspace member matches no kind | "unclassified" (3.2) |
| kind glob matches a folder without a manifest | allowed (docs, assets); `requires` still applies |

The rule: **the native file wins for what it owns** (dependencies, versions, members); **the contract wins for what only it owns** (kinds, rules, licences, cross-ecosystem edges, toolchain pins). When both state a toolchain version, the contract is the source and Hallmark offers to rewrite the native file.

## 10. Decisions of this file

1. **Read native manifests; declare only what they cannot state** (DEC-0007). Strongest counter-argument: reading every ecosystem's manifest correctly is a long tail (npm workspaces protocol variants, Cargo `workspace = true` inheritance, uv workspaces, Go replace directives). It is still cheaper than asking users to sync two lists, which is exactly the failure turbo documents [T14]. I would change my mind if parsing a manifest family proved unreliable enough that users preferred declaring edges; then add `edges = "declared"` per ecosystem.
2. **Tasks use Assay's field names and `checks.toml` is a task source** (DEC-0008). Counter: Assay's format was designed for sandboxed checks with images; `image` and `requires` mean nothing to a local runner. They are accepted and recorded, as Jig already does with `isolation = "local"` [I3]. Change my mind if Fonderie changes the format incompatibly; then Hallmark pins a version of it.
3. **No input = no cache.** Counter: users will see fewer cache hits at first than with Turborepo. That is the right trade for a tool whose promise is certification.
4. **Unknown keys are errors.** Counter: forward compatibility with newer layers. Answered by `requires_hallmark` in layers.
5. **Schema as Rust types, exported to JSON Schema; LSP later.**
