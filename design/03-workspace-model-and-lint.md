# 03. The workspace model and the workspace lint

`codebase check` is a lint over a model of the repository, not over code. This file defines the model, how it is built per ecosystem, the rule engine and its three levels, the language choices, and where Codebase stops and other tools start.

## 1. The model

The model is an immutable value built once per run, then queried by every rule. It is also the public data product (`codebase workspace --json`), which Jig and Bench can read ([16](16-jig-bench-integration.md)).

```text
Workspace
├─ root: Path, vcs: {kind: git, head, branch, dirty, shallow, sparse, worktree}
├─ contract: EffectiveContract (with provenance of every value: layer, file, line)
├─ projects: Map<ProjectId, Project>
│    Project { id: "packages/runtime", aliases: ["npm:@forgeron/runtime"],
│              kind, tags, languages: [typescript], manifests: [Manifest],
│              licence: {declared, effective, root}, owners: [from CODEOWNERS],
│              tasks: [TaskId], files: FileIndex (lazy) }
├─ edges: Vec<Edge>
│    Edge { from, to, source: Manifest{path,line} | Declared{line} | Inferred{how},
│           ecosystem, scope: normal|dev|build|peer|optional, version_req }
├─ external: Map<PackageRef, External>  (npm:react@19.1.0, cargo:serde ^1)
├─ licences: Vec<LicenceRoot { path, spdx, file_hash }>
├─ toolchains: Map<Tool, Pin { version, source: contract|native file }>
├─ files: RepoIndex  (git ls-files + untracked-not-ignored, path → {mode, size, oid})
└─ docs: Map<Path, DocIndex>  (headings, links, mentions; only for files rules ask about)
```

Choices in that shape:

- **The file index comes from git**, not a filesystem walk: `git ls-files -s` gives paths, modes and blob ids in one call, already ignoring `.gitignore`d files. Untracked files are added with the `ignore` crate [X70] (same matcher as ripgrep). On Forgeron this is what keeps `.claude/worktrees/*/` (which contain 20+ copies of `moon.yml` [I1]) out of the model: they are git-ignored. A filesystem walk that forgot this would see 60 projects instead of 39. See [13](13-forgotten-and-wrong.md) §W.
- **Contents are lazy.** A rule that only needs file existence never reads a byte. A rule that greps docs reads only the docs it names.
- **Every value keeps its provenance**, so a finding can point at the manifest line or the layer that set a rule, which is what SARIF and annotations need.

## 2. Building the model per ecosystem

| Ecosystem | Projects from | Edges from | Version requirement | Pitfalls (handled) |
| --- | --- | --- | --- | --- |
| npm/bun/pnpm/yarn | `package.json#workspaces` globs (pnpm: `pnpm-workspace.yaml`) | `dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies` whose name is a workspace package; `workspace:` protocol | the string | `workspace:*` vs a registry version of the same name; `catalog:` (pnpm, bun); `file:`/`link:`; `overrides`/`resolutions` |
| Cargo | `[workspace] members/exclude` globs | `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, target-specific tables, with `path =` or `workspace = true` resolved through `[workspace.dependencies]` | caret by default | `package = "real-name"` renames; `default-members`; features don't create edges; virtual manifests |
| Python (uv / PEP 621) | `[tool.uv.workspace] members`; otherwise each `pyproject.toml` | `[project] dependencies` names matched to workspace members; `[tool.uv.sources] x = { workspace = true }`; dependency groups (PEP 735) | PEP 440 | name normalisation (PEP 503: `-`, `_`, `.` equivalent); Poetry's `[tool.poetry]` legacy |
| Go | `go.work` `use` directives; otherwise each `go.mod` | `require` lines whose module path is a workspace module; `replace => ./path` | semver | module path ≠ directory; `replace` to local paths is the real edge; minimal version selection |
| Others (Java/Gradle, .NET, Swift) | plugin (WASM, tier 4+) | plugin | | not in v1 |

Implementation: one `Ecosystem` trait (two real uses from day one: npm and Cargo, satisfying Fonderie's "no abstraction without two uses" [I2]), each producing `(projects, edges, externals)` from manifests only. **No resolver is run** (no `npm install`, no `cargo metadata`): the model must build on a fresh clone without network or toolchains. `cargo metadata` would be more exact (it resolves `workspace = true`, renames, target tables) but needs cargo installed and may touch the network; it is an optional cross-check (`codebase doctor --deep`), and the differential test in §9 compares the two.

### Cross-language edges

Three ways an edge crosses ecosystems, all real in Forgeron:

1. **Build output consumed by another ecosystem**: `packages/blueprint/wasm/` is built from `crates/fg-blueprint` and committed [I1]. No manifest says so. Declared: `depends_on = ["crates:fg-blueprint"]`.
2. **A tool used by tasks**: wasm-bindgen's CLI version must equal the crate's version in `Cargo.lock` (comment in `crates/moon.yml` [I1]). Expressed as a toolchain pin `from = "Cargo.lock:wasm-bindgen"` and a rule that compares them.
3. **Generated types**: ts-rs generating TypeScript from Rust (Fonderie's stack plans ts-rs [I2]). Declared edge plus an `outputs` declaration on the generating task.

Rule `edges-match-manifests` (built in): every declared same-ecosystem edge must also be in the manifest (otherwise it is a lie that hides a missing dependency), and every declared cross-ecosystem edge must point to a project whose task produces something the dependent's task inputs (otherwise the edge is decoration). The second half needs tasks, so it is a warning until the engine tier.

## 3. The rule engine

### 3.1 One rule = one function over the model

```text
Rule { id, level: L1|L2|L3|Delegate, selector: Selector, severity, locked,
       fix: FixSpec?, message, docs_url, selftest: {pass: Fixture, fail: Fixture} }

evaluate(rule, model) -> Vec<Finding>
Finding { rule, severity, project?, location?: {path, line, col}, message, fix?: Edit[] }
```

All rules are **pure functions of the model** (and the contents of files they declare they read). No rule touches the network, the clock (except waiver expiry, computed once per run from a single `now` injected at start) or the environment. This gives: determinism, parallelism (rayon over rules × projects), caching of results by `(rule hash, model slice hash)`, and safety (a rule from an org policy repo cannot exfiltrate).

This mirrors Jig's three levels (content, state, env) [I3]. Codebase's `check` is entirely at Jig's "content" level, which is why it can run in a pre-commit hook. Rules that need the machine (is gitleaks installed? does the registry have this version?) are `codebase doctor`, never `check`.

### 3.2 Level 1: declarative TOML

Covers what I estimate is 80 % of real rules, judging by Forgeron's scripts and the base files of the four group repos [I1]–[I4]:

| Primitive | Example |
| --- | --- |
| `requires` (file globs exist) | every template has `forgeron.config.ts` and at least one `tests/*.test.ts` |
| `forbids` (file globs absent) | no `.env` committed; no `package-lock.json` when manager is bun |
| `require_mention` | each project is mentioned in `docs/ARCHITECTURE.md` |
| `file_contains` / `file_matches` (regex, anchored) | `CLAUDE.md` is exactly `@AGENTS.md\n` |
| `json_path` / `toml_path` equals / matches / exists | `package.json#license == "Apache-2.0"`; `Cargo.toml#lints.workspace == true` |
| `deps.rule` (allow/deny/allow_only on edges by selector) | apps never depended on |
| `versions.exact` per ecosystem/kind | no `^`/`~` in `package.json` of apps |
| `licence` per path | outbound licence roots and SPDX fields |
| `toolchain.pinned` | every toolchain exact and consistent with native pins |
| `commit-msg` | Conventional Commits (built-in parser, config: types, scopes from project ids) |
| `codeowners.covers` | every project has an owner line that GitHub would accept |

### 3.3 Level 2: expressions (CEL)

When a rule needs a condition over model fields:

```toml
[[rule]]
id = "published-packages-have-exports"
for = "kind:package & lang:typescript"
when = "!manifest.npm.private"
expr = "has(manifest.npm.exports) && manifest.npm.files.exists(f, f == 'dist')"
message = "A published package declares `exports` and ships `dist/`."
```

```toml
[[rule]]
id = "agpl-only-in-apps"
expr = "project.licence.effective != 'AGPL-3.0-only' || project.kind == 'app'"
```

### 3.4 Level 3: scripts (Starlark), only when needed

For rules that need loops over files, parsing, or aggregation across projects:

```python
# rules/architecture_table.star — every row of the table names an existing project, and vice versa
def check(ws, ctx):
    doc = ws.read_markdown("docs/ARCHITECTURE.md")
    rows = {r["path"] for r in doc.tables(heading = "Packages")}
    for p in ws.projects(kind = "package"):
        if p.path not in rows:
            ctx.report(project = p, message = "missing from the Packages table",
                       fix = ctx.fix_append_row(doc, "Packages", {"path": p.path}))
    for path in rows:
        if not ws.project(path):
            ctx.report(location = doc.location_of(path), message = "row names no project")
```

### 3.5 Delegate rules

```toml
[[rule]]
id = "import-rules"
delegate = { task = "deps", selftest = "deps-selftest", parse = "exit-code" }   # or "sarif", "json:eslint"
```

A delegate rule passes if the task exits 0 and (when declared) its self-test passes. Findings of tools that emit SARIF are merged into Codebase's report with their own locations. This is how Codebase covers dependency-cruiser, cargo-deny, knip and gitleaks without reimplementing them, and how it certifies the owners' existing self-test discipline (Forgeron `deps:selftest`, Fonderie `lint-selftest` [I1][I2]). Delegate rules are the only rules that execute code; they run through the engine (or a plain subprocess before the engine exists) and are cached on their task key.

## 4. Language choice for levels 2 and 3

Facts gathered on 2026-11-22 from crates.io and project READMEs [X31]–[X39]:

| Candidate | Crate, licence, state | Determinism / sandbox | Familiarity | Fit |
| --- | --- | --- | --- | --- |
| **CEL** | `cel` 0.16.0 (2026-11-14), MIT; CI runs the cel-spec conformance suite, gaps tracked [X31]; spec: linear time, mutation-free, not Turing-complete [X32] | by construction | Kubernetes ValidatingAdmissionPolicy, Google IAM conditions, Envoy (background knowledge, **unverified** here) | **L2: yes** |
| **Starlark** | `starlark` 0.14.3 (2026-11-21), Apache-2.0, "a deterministic language", Buck2 depends on it [X33] | deterministic; no I/O unless the host gives it; frozen values | Bazel/Buck2 users; Python-like for everyone else | **L3: yes, later** |
| Rego | `regorus` 0.15.0, MIT+Apache+BSD, "mostly compliant" with OPA 1.2 [X34] | yes | Conftest/OPA users only; Datalog semantics surprise everyone else | no: wrong mental model for "list files and compare" |
| Rhai | 1.27.0, MIT/Apache, sandbox limits claimed [X35] | configurable limits | nobody outside Rhai | no: an unfamiliar language is a tax on every policy author |
| Lua (mlua) | 0.12.2, MIT; `sandbox` only with Luau; "a huge amount of unsafe code" [X35] | Luau sandbox | moderate | no: C dependency, unsafe surface |
| JS (boa / rquickjs) | boa 0.22, rquickjs 0.14 (QuickJS C) [X35] | not designed as sandboxes | very high | no for v1: large surface, async temptation, determinism not given |
| WASM plugins | wasmtime 51.0.0, Apache-2.0 WITH LLVM-exception; fuel and epoch interruption; component model Tier 1 [X36]; extism 1.41, BSD-3 [X37] | strong isolation, fuel | authors write Rust/Go/TS compiled to WASM | **for ecosystem plugins (tier 4+), not for rules** |

Recommendation: **CEL for L2 now; Starlark for L3 when three real rules cannot be written in L1/L2; WASM for language plugins later.** As technology choices these are Bench needs, not verdicts ([11](11-architecture-and-codebase.md) §12, need drafts BN-01 and BN-02). Preliminary rings, as hypotheses: CEL `trial`, Starlark `assess`, regorus `hold` for this need, wasmtime `assess`.

Strongest counter-argument against two languages: users must learn two syntaxes, and Starlark alone can do everything CEL does. Answer: CEL fits in one TOML string, cannot loop forever, and covers the common "condition" case with no file to create; Starlark is opt-in. What would change my mind: if after three months of dogfooding no L2 rule exists that L1 could not express, drop CEL and go L1 + Starlark.

### 4.1 The API scripts and expressions see

Read-only, versioned (`api = 1` declared by each Starlark file), the same names in CEL and Starlark:

| Name | Type | Notes |
| --- | --- | --- |
| `project` | `{id, path, kind, tags, languages, licence{declared,effective}, owners, manifest{npm,cargo,py,go}}` | the project under evaluation (selector-bound rules) |
| `ws.projects(kind=, tag=, lang=)` | list | |
| `ws.edges(from=, to=, scope=)` | list of `{from,to,source,scope,version_req}` | |
| `ws.files(glob)` | list of `{path, size, mode}` | from the git index; no content |
| `ws.read(path)`, `ws.read_toml/json/yaml/markdown(path)` | content | each read is recorded; the rule's cache key includes those blobs' ids |
| `ws.toolchains` | map | |
| `ctx.report(...)`, `ctx.fix_*(...)` | sink | Starlark only |
| `now` | date | injected once; only for waivers and "older than" rules |

Not available: environment variables, network, process execution, absolute paths, files outside the repo, randomness, wall-clock time other than `now`. Starlark gets `max_steps` (starlark-rust has evaluation limits; exact API **unverified**) and a wall-clock guard on the host side; CEL is linear by spec.

## 5. Import graphs: not in v1

Should Codebase parse source code (tree-sitter, MIT, 0.27.2 [X39]) to build import graphs?

- Forgeron's import rules are dominated by folder-level rules *inside* packages (`blueprint-core-is-framework-free`, `registry-door-is-index`, `gateway-kernel-is-a-leaf`...) that need module resolution with TypeScript path mapping, `exports` conditions and type-only imports [I1]. dependency-cruiser does that; tree-sitter alone does not resolve modules.
- Fonderie's are enforced by `deny.toml` wrappers and clippy `disallowed-types` [I2], which see things tree-sitter cannot (types, macros).
- Doing it badly is worse than not doing it: a false "no violation" from a naive import scanner is a certification lie.

Decision (DEC-0012): **no source parsing in v1. Certify the existing tools via delegate rules and their self-tests.** Revisit when (a) a customer needs project-level import rules in a language with no good tool (Go has none as complete as dependency-cruiser, from background knowledge, **unverified**), or (b) the "neutral entry point" family (Forgeron's `check-neutral.ts`, a transitive "no `node:*` reachable from this entry") recurs in three repos. Then: tree-sitter for import extraction, the ecosystem's own resolution rules reimplemented for the simple cases, `--explain` showing the resolution chain, and a self-test corpus per language. ast-grep (MIT [X39]) is the alternative for pattern rules; its YAML rule format could be accepted by a delegate rule today without any work.

## 6. Severities and exit codes

| Severity | Meaning | Exit |
| --- | --- | --- |
| `error` | the repository does not conform | 1 |
| `warning` | will become an error (announced with a date), or advisory | 0 (1 with `--strict`) |
| `info` | facts worth knowing (unclassified directory, unused waiver) | 0 |

Exit codes: 0 conform, 1 non-conform, 2 contract invalid, 3 internal error (bug: please report), 4 environment problem (missing delegate tool). The distinction between 1 and 2/4 matters for CI dashboards.

## 7. Waivers

```toml
[[waiver]]
rule = "exact-versions"
project = "packages/playground"
match = "devDependencies.typescript"     # optional narrower scope
reason = "Pinned by the playground's upstream template; removed with MIS-0031."
expires = "2027-02-15"                   # required
owner = "@elydelva"                      # required
ticket = "https://github.com/bloomery-sh/forgeron/issues/312"   # optional
```

- No waiver without expiry; the org policy sets `waivers.max_days` (default 90). An expired waiver is an error that names the owner.
- A waiver that matches nothing is an `info` ("unused waiver, delete it"), so waivers do not rot.
- Locked rules cannot be waived (02 §6).
- `codebase status` counts waivers per repo: a fleet with many waivers on one rule is a signal the rule is wrong ([13](13-forgotten-and-wrong.md) §B4).

## 8. Autofix

- Fixes are data: a list of edits `{create|replace|patch|append, path, content|range}`, computed by the rule, applied by Codebase. Rules never write files.
- `codebase check --fix` applies only fixes marked `safe` (creating a missing file from a layer template, adding a line to a list); `--fix=all` applies the rest after showing a diff and asking (TTY) or refusing (non-TTY without `--yes`).
- Every fix is re-checked: after applying, the rule must pass for that finding. A fix that does not fix is a bug in the rule, caught by the self-test (`fail` fixture + fix = `pass` fixture).
- Manifest edits preserve formatting: `toml_edit` for TOML; for JSON, an edit-in-place that keeps key order and indentation (a format-preserving JSON editor must be written or chosen: Bench need BN-07).

## 9. Self-tests

Every rule ships two fixtures, and the official layers' CI fails if any rule lacks them:

```text
rules/documented-in-architecture/
  rule.toml
  pass/   codebase.toml  docs/ARCHITECTURE.md  packages/a/package.json
  fail/   codebase.toml  docs/ARCHITECTURE.md  packages/a/package.json  packages/b/package.json
  expect.toml            # fail → exactly these findings (rule, project, line); fix → equals pass/
```

`codebase rules test [path]` runs them. This generalises what both owners' repos already do by hand (Forgeron's `deps-selftest.ts` writes offending files and expects each rule to fire; Fonderie's `lint-selftest` with "clean twins that must pass") [I1][I2]. Org policy repos get the same command, so a company's custom rule is tested like an official one. A delegate rule's self-test is the delegate tool's own self-test task.

Other test layers: property tests of the model builders (proptest, as in Fonderie [I2]) with generated manifests; golden tests of `--json` and SARIF output (insta); and a differential test of the Cargo builder against `cargo metadata` and of the npm builder against `bun pm ls`/`npm query` on a corpus of public repos (§10).

## 10. Performance on large repositories

Targets (estimates for design, to be measured): `check` under 300 ms on Forgeron-size (≈40 projects, ≈5k files), under 3 s on 2,000 projects / 500k files, warm.

- One `git ls-files -s` (or gix index read: gix 0.90, Apache-2.0 [X70]) instead of a directory walk; no content read unless a rule asks.
- Rules × projects evaluated in parallel (rayon); CEL programs compiled once per rule.
- Result cache: `(rule_hash, inputs_hash) → findings`, where `inputs_hash` covers the model slice and blob ids the rule read. Stored in the machine-wide store ([06](06-engine.md) §5).
- `--staged` and `--affected` restrict selectors to projects whose files changed (pre-commit stays fast).
- Sparse checkouts: rules that require a file in a project absent from the sparse cone are skipped with an `info`, never failed ([13](13-forgotten-and-wrong.md) §W).

## 11. Relation to existing tools

| Tool | Relation |
| --- | --- |
| dependency-cruiser | delegated; Codebase certifies its config exists and its self-test passes |
| cargo-deny | delegated for bans, licences, advisories, sources; Codebase reads `deny.toml` bans for the fleet view |
| clippy `disallowed-*` | out of scope (code lint); certified by "workspace lints inherited" rule |
| ArchUnit (JVM) | same category as dependency-cruiser; delegated if a Java layer exists |
| Conftest/OPA | different model (policies over config documents); Codebase can call Conftest as a delegate; not imitated |
| knip | delegated (unused files/deps are code-level) |
| Scorecard | complementary: security posture of GitHub settings; can be a delegate in CI |
| repolinter | the closest ancestor (archived 2026-02-06 [RL1]); its rule types are a subset of L1; an importer for `repolinter.json` is cheap and gives a migration path |
| Jig `jig check` | a separate graph of entities; Codebase knows `.jig/` as a layer and runs `jig check` as a delegate ([16](16-jig-bench-integration.md)) |

## 12. Decisions of this file

1. **The model is built from git's index and native manifests only, with no resolver and no network** (part of DEC-0007). Counter: `cargo metadata` is exact. It is kept as a differential oracle.
2. **Rules are pure functions of the model; machine-dependent checks belong to `doctor`.** Counter: some users want "gitleaks is installed" in `check`. They get it as a delegate rule, whose missing tool is exit 4, not a conformance failure.
3. **CEL for L2, Starlark for L3 on evidence of need, WASM for ecosystem plugins** (DEC-0009 to DEC-0011, pending Bench).
4. **No import-graph parsing in v1; delegate and certify** (DEC-0012).
5. **Waivers always expire; locked rules cannot be waived** (DEC-0017).
6. **Every rule ships pass and fail fixtures; a fix must turn the fail fixture into the pass fixture.**
