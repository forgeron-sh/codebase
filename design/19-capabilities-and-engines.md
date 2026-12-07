# 19. Capabilities and engines

Written 2026-12-05 after the owner's proposal in chat: a repository, a package or a layer must have a standard hygiene (format, lint, static analysis, secrets, tests, git hygiene), Codebase installs the tools at the pinned version, runs them, and shows one standard output, so that no `lefthook.yml`, no `.pre-commit-config.yaml` and no static-analysis config file lives in the repository, and the tool behind each capability can be swapped. Editors and AI go through Codebase too. This file is the central piece of the repository-infrastructure plan of [16](16-repository-infrastructure-map.md): [17](17-git-hooks-and-secrets.md) (hooks and secrets) and [18](18-dependency-health.md) become consumers of it. Choices are DEC-0071 to DEC-0074, accepted by the owner on 2026-12-05 with the recommended answer to each open question (section 11). The fast engines are chosen by the benchmarks of section 12. Efforts are estimates.

## 1. The idea, and why it is the right centre

Today the contract says what a repository **is** (files, kinds, licences, who may depend on whom) and says how to **run** things (tasks). It does not say what a repository **must be able to do**. That is the gap this file fills:

- A **capability** is a named duty of a project: `format`, `lint`, `static-analysis`, `typecheck`, `test`, `secrets`, `commit-msg`, `licence`, `audit`, `spelling`... The contract and the layers say which capabilities a kind of project must have.
- An **engine** is a tool that provides a capability: rustfmt, clippy, Biome, Prettier, Ruff, ESLint, gitleaks, osv-scanner. An engine is data (a tool manifest that exists, plus an adapter that is new), never code of Codebase.
- Codebase **installs** the engine at the version of `codebase.lock`, **renders** its configuration from the contract, **runs** it (on the whole project, the affected projects or the staged files), **normalises** what it says into one diagnostic format, and **caches** the result.

Why it is the right centre, and why before the hooks:

1. It removes the files the owner wants gone: a hook manager's file, tool configs, per-tool CI jobs. The contract is the only place a person edits.
2. It is the generalisation of what already exists. A *delegate rule* (dependency-cruiser, gitleaks, DEC-0012, DEC-0033) is one engine of one capability, written by hand. The workflow of INI-0012 is the schedule. The cache keys a task instance. The tool store and `codebase.lock` install and pin. What is missing is the layer between "a capability is required" and "this command is run": the engine model and the adapter.
3. It makes hooks trivial and uniform: a hook step is a capability on the staged files (17 §4 is amended below), not a hand-written command.
4. It is what no neighbour does. pre-commit and lefthook run commands; Nx and moon run tasks; Super-Linter and MegaLinter bundle engines in one container image with their own config files; none ties required capabilities to a contract, pins engines in a lock, swaps them and keeps one report.

The risk is the classic one of an abstraction over many tools: leaks. Section 8 is about that.

## 2. Capabilities

A capability is defined by data in a layer (`layers/base/capabilities/<name>.toml`), not by Rust:

```toml
schema = 1
name = "format"
description = "Source files are formatted in one style."
scope = "files"                 # files | project | repository
modes = ["check", "fix"]        # what an engine may be asked
selectors = ["lang:*"]          # which projects it can apply to
speed = "fast"                  # the class hooks use to pick capabilities (fast | normal | slow | network)
result = "diagnostics+edits"    # diagnostics | diagnostics+edits | verdict
```

The catalogue proposed for the first release (a layer may add its own):

| Capability | Scope | Modes | Hook-fast | Candidate engines (to be confirmed engine by engine, see 4) |
| --- | --- | --- | --- | --- |
| `format` | files | check, fix | yes | rustfmt; **oxfmt**, Prettier, Biome; Ruff format; gofmt |
| `lint` | files or project | check, fix | per engine | clippy; **oxlint**, Biome, ESLint; Ruff; golangci-lint |
| `typecheck` | project | check | no | `tsc`, mypy, pyright; `cargo check` |
| `static-analysis` | project | check | no | engines of the ecosystem (clippy pedantic, Semgrep-class engines when licences allow) |
| `test` | project | check | no | **cargo nextest**, **vitest**, pytest, go test |
| `secrets` | files, range, repository | check | yes | gitleaks, Betterleaks (17 §7.2) |
| `commit-msg` | message | check | yes | built in (MIS-0003) |
| `git-hygiene` | files, repository | check | yes | built in: size, conflict markers, case collisions, protected branch (17 §8) |
| `licence` | project | check | no | cargo-deny, a manifest reader (18) |
| `audit` | project | check | network | osv-scanner, cargo-deny (18) |
| `shell`, `yaml`, `actions`, `dockerfile`, `markdown` | files | check, fix | yes | shfmt, actionlint, yamllint-class, markdownlint-class (licences to check, 8) |

Three engines of this table are not new: `commit-msg` and `git-hygiene` are rules (the engine is Codebase itself), and `test` is the task that exists. The model treats them like any other capability, which is the point: one list of duties, and `check` tells which are missing.

## 3. Requiring capabilities

```toml
# layers/rust/layer.toml (excerpt)
[kinds.library]
requires_capabilities = ["format", "lint", "test", "secrets", "licence"]

# codebase.toml of a repository
[capabilities.lint]
engine = "clippy"                # or a list, or "recommended"
prefer = "fast"                  # fast | thorough, when several engines fit

[capabilities.format]
engine = "biome"                 # swaps the default for every TS project

[project."packages/legacy".capabilities]
lint = { waive = "no linter for this generated tree", expires = "2027-02-01", owner = "@elydelva" }
```

- **A rule of the base layer, `capability-missing`**, reports a project of a kind that requires a capability when no engine is declared or resolved for it. It is a content-level rule (it reads the contract, the model and the lock), so `check` runs it with no tool installed. Like the other base rules it is a warning until a date, then an error (`becomes_error`), and a waiver has an owner and an expiry (DEC-0017). This is how "each project must have lint, format, static analysis" is enforced.
- **Resolution order**: the project, its kind, the repository contract, the layers in the order of `extends`, then the recommended engine of the ecosystem. The first that names an engine wins; a locked layer can fix it (DEC-0016).
- **`engine = "recommended"`** is what a new repository gets: Codebase's default per ecosystem, itself versioned in the layer, so a better engine becomes the default through a layer update (INI-0002) and a migration, not through a Codebase release.
- **`check` does not run engines.** It verifies presence and resolution (level of dependence "content", `design/03` §3). `codebase run check` runs them, which keeps `check` fast and offline.

## 4. Engines

An engine is a manifest (the existing tool manifest, `docs/tools.md`, which says where to download and how to verify) plus an **adapter** that says how to use it as a capability. The adapter is data:

```toml
schema = 1
engine = "biome"
provides = ["format", "lint"]
tool = "biome"                   # the tool manifest, pinned in codebase.lock
selects = ["**/*.{ts,tsx,js,jsx,json,jsonc,css}"]
speed = "fast"

[format.check]
run = "biome format --colors=off {files}"
files = "staged-or-project"      # how {files} is filled (17 §4)
parse = "biome-json"             # an output parser of Codebase, see below
[format.fix]
run = "biome format --write {files}"

[config]
render = "biome-json"            # how the common settings become the engine's own config (section 5)
```

**Output parsers.** The first versions ship a small set of parsers in Rust, each tested against fixtures: SARIF, `json-path` (a declarative mapping of fields of a JSON output to diagnostic fields), `regex` (line-oriented text: `file:line:col: message`), unified-diff (a formatter's `--check` diff turned into edits), JUnit (`codebase-junit` already reads it), and a few named parsers where a tool's JSON deserves its own (`cargo --message-format=json` for clippy and rustc). No plugin code in v1: a WASM adapter belongs to INI-0008, when demand is evidenced (three requests).

**Certified like rules.** Every adapter has fixtures (a file with a known defect, the expected normalised diagnostics) run by `codebase rules test`-style self-test, on the three systems where the tool runs. An engine version is pinned in the lock and the adapter declares the range it was certified for; a version outside the range is a warning, not a silent run. This is the same discipline as DEC-0012 (certify the delegate through its own tests).

**Licences.** The tool manifest schema already refuses GPL, AGPL and LGPL (`docs/tools.md`, DEC-0030), and the project's own rule is "no GPL dependency". Several popular linters are GPL (ShellCheck, hadolint and golangci-lint are, as far as I know: **verify** each before listing it). Running a GPL program as a separate process is not linking, and DEC-0033 made that distinction for trufflehog, but kept permissive tools as defaults. Open question Q-C4.

The engines in bold in section 2 are the first ones, chosen by the benchmarks of section 12; the others are candidates: each one becomes an engine only through a mission that reads its primary sources, as the Node manifest did (MIS-0029), and certifies its adapter.

## 5. Configuration without files in the repository

The owner's wish is that the repository holds no tool config. The design that follows:

1. **Common settings in the contract**, per capability, in the vocabulary of the capability, not of a tool:

   ```toml
   [capabilities.format]
   line_width = 100
   indent = { style = "space", width = 2 }
   quotes = "double"

   [capabilities.lint]
   level = "strict"                       # recommended | strict | pedantic, defined per engine in its adapter
   rules = { "no-unused" = "error" }      # normalised rule ids (section 6), mapped by the adapter
   ```

2. **A native escape hatch**, because a common vocabulary will never cover a tool: `native = { ... }` (inline, in the engine's own syntax, passed through untouched) or `native_file = "tools/biome.json"` (a file the owner chooses to keep). Both are part of the cache key. Using the hatch is allowed and visible: `codebase explain engine lint` says which settings are translated and which are native, so the loss of portability is a known quantity.
3. **Rendering at run time**: the adapter turns the settings into the engine's own config (a `biome.json`, a `ruff.toml`, a `.golangci.yml`, `rustfmt` flags) under `.codebase/engines/<engine>/<digest>/` and passes it by flag or environment variable. The directory is ignored by git (the base layer adds it to `.gitignore`), content-addressed, and the digest of the rendered config is part of the cache key, so a changed setting is never a false hit (DEC-0060).
4. **Where a tool insists on a file at the project root** (some editors' integrations, some tools that walk up from the file), the compatibility mode of section 9 generates it under `.codebase/` and points the tool at it by path; a root file is the last resort and is marked as generated.
5. **Honest limit**: settings that no common vocabulary can express (a plugin's rule options, a type-aware lint rule) go through the escape hatch. A repository with many of them gains little from swapping engines, and the design does not pretend otherwise.

## 6. One standard output

Every engine's output is normalised into one **diagnostic**, `codebase-diagnostic/1`:

| Field | Meaning |
| --- | --- |
| `capability`, `engine`, `engine_version` | who said it; shown only when asked, so the developer sees "lint" and not a brand unless they look |
| `rule` | the engine's own id (`clippy::needless_return`) and, where the adapter knows one, a normalised id shared across engines (`no-unused-variable`) |
| `severity` | error, warning, info, mapped by the adapter, then by the contract's levels (DEC-0009) |
| `path`, `range` | file, line and column span |
| `message`, `fix_text` | what and how, in Codebase's form (DEC-0039); an engine's message is kept as `detail` |
| `edits` | the exact text edits of an autofix, when the engine gives them |
| `docs` | a link, when known |

This is the existing finding of `codebase check`, extended with a range and edits, so one type serves rules, delegates and engines. The existing outputs carry over: terminal, `--report-md`, GitHub annotations and check runs (`docs/ci.md`), SARIF, JSON, JUnit. Three new consumers need the edits and the ranges: `codebase fix` (apply edits of the engines that give them), the LSP surface and the MCP surface of section 9.

Normalised rule ids are a convenience, never a promise: two linters agree on a handful of rules and disagree on thousands, and the adapter maps only what it can.

The type, its JSON Schema and the five parsers are built (MIS-0092, crate `codebase-diagnostic`, `docs/diagnostics.md`): a range is lines and columns in Unicode scalar values with an exclusive end, a parser leaves the capability, engine and version to the caller, and `to_finding` keeps what a `Finding` cannot hold in its `detail`.

## 7. Cache, speed and the hooks

- A capability run is a task instance of the existing graph: its key is the engine, its version, the digest of the rendered config, the command and the digests of the files (DEC-0060). A `format` check on an unchanged project is a hit, whoever asked and wherever (hook, CI, `run check`).
- `speed` per engine and the `prefer` setting give Codebase something to recommend and to choose with: a hook runs the capabilities of class `fast` on the staged files by default, pre-push adds `normal` on the affected projects, CI runs everything. The user may override per hook, as in 17 §4.
- **17 §4 is amended**: a hook step is a capability (`{ capability = "format", scope = "staged", fix = "restage" }`) or a task or workflow as before. The `staged` variant of a task is the generalisation of an engine's `files` setting. `[hooks.pre-commit]` may say `capabilities = "fast"` to mean every required capability of class `fast`, so a repository that requires `format`, `lint` and `secrets` gets them at commit time with no further line.
- Engine switch and the cache: moving from Prettier to Biome changes the key of every format task, as it should.

## 8. What can go wrong

| Problem | Why it is real | What the design does |
| --- | --- | --- |
| Leaky abstraction | each engine has settings the others lack | the escape hatch, `explain engine`, a vocabulary kept small on purpose |
| Switching the formatter reformats everything | two formatters differ on thousands of lines | `codebase engine switch format biome` runs the new engine in fix mode as one commit, writes the sha to `.git-blame-ignore-revs`, and refuses on a dirty tree; the cache is not shared across engines |
| A hidden tool is hard to debug | "which tool said that, with what config?" | `codebase explain engine <capability> [path]` prints engine, version, command, rendered config path and digest; `--engine-raw` prints the engine's own output; `codebase exec` reproduces it natively. Opacity is a default of the *display*, never of the facts |
| Adapter rot | a tool changes its JSON | adapters carry a certified range, fixtures run in CI against the real pinned tool, a failed parse is an error naming the adapter and the version |
| Supply chain | Codebase now downloads and runs many tools | already the model of INI-0003: pinned, sha256 per platform, safe extraction, strict environment, no network in hooks (DEC-0068) |
| Monoculture of recommendations | Codebase's defaults become the group's defaults | acceptable, and the same lever as layers: the default is versioned and a repository overrides it |
| Scope creep | this can absorb every linter | a capability enters the catalogue only with an owner use for it; a new engine only through a mission with primary sources and fixtures |

## 9. Editors and AI

> Amended by DEC-0090 (2026-12-07): the CLI with `--json` and the guides under `.codebase/` is the agent interface; there is no MCP server, so item 2 below is dropped. DEC-0082 renamed capability to duty and engine to adapter and tool; DEC-0083, DEC-0084 and DEC-0091 changed where adapters live and what a result is. This file keeps its original words.

The owner's priorities: everything through Codebase; an AI-first workflow where nobody opens an editor, with a compatibility mode for those who still do; ideally a language server. Four surfaces, in the order recommended:

1. **The CLI and the hooks, with `--json`** (exists, improved by this plan). An agent that runs `codebase run check --json` or commits gets normalised diagnostics, edits and fix text. This serves the AI-first case without any new protocol.
2. **MCP** (DEC-0034, proposed, read-mostly). Tools: `diagnostics(path)`, `explain(capability)`, `fix(path)` (returns edits, the agent applies them), `run(capability)`. Cheap, because the diagnostic type already exists; it is the best use of the normalised output for agents.
3. **Editor compatibility mode**. `codebase editor setup vscode|zed|neovim|jetbrains` (a) makes engine binaries reachable at stable paths, `.codebase/bin/<tool>` pointing into the machine-wide store (`$CODEBASE_HOME/tools`, DEC-0023: one copy per machine, shared by worktrees, which is why the repository does not hold them; a copy on Windows or the opt-in shims of DEC-0020 where symlinks are unavailable), (b) renders native configs under `.codebase/compat/` (git-ignored), and (c) writes the editor's workspace settings so that its own extension for the tool reads them. The settings file of an editor is a file; `setup` writes it to the user-level or git-ignored location where the editor allows, and says when it cannot. This costs little and serves the last holdouts without Codebase running as a server. Honest limit: the editor then runs the tool itself, outside the cache and the normalised output, and drift between the editor's view and `run check` is possible but small, since both use the same binary and config digest.
4. **`codebase lsp`, a proxy that multiplexes engines**. Prior art shows the idea works and where it stops: `efm-langserver` and similar general-purpose servers wrap command-line linters and formatters as a language server, and LSP multiplexers such as `lsp-proxy` and `pylspmux` let several servers share a file. What `codebase lsp` would do: speak LSP to the editor; for engines that have their own server (Biome, Ruff and the ESLint server have one; verify per engine), start it at the pinned version with the rendered config and relay it; for engines that are command-line only, run them on the buffer (stdin mode where the tool has one, a temporary file otherwise) on open and save and publish the normalised diagnostics itself; route `textDocument/formatting` to the `format` engine and code actions to the edits of the diagnostics. **What it would not do**: language intelligence (completion, go to definition, rename). That belongs to rust-analyzer, `tsserver` and their kind, which are not capability engines; the editor keeps its own and `codebase lsp` stays out of their way (a later opt-in passthrough is possible). This is the largest and least proven item (L), and a proxy adds a failure mode to every keystroke. It comes last, after a spike that measures latency on a real repository.

Recommendation: 1 now (it exists), 2 with the first capabilities, 3 after, 4 only on evidence that the compatibility mode is not enough.

## 10. Order of work and what changes in the plan

Capabilities and engines come **before** the hooks, because the hooks, the secrets and the dependency checks are all capabilities with engines:

1. **INI-0015 capabilities and engines** (new): the model, the adapters and parsers, `capability-missing`, config rendering, `explain engine`, `fix`, the first engines (Rust: rustfmt, clippy; TS: Biome and one alternative to prove the swap).
2. **INI-0013 hooks and secrets**, rebuilt on top: hook steps are capabilities; `secrets` is a capability with the gitleaks engine, DEC-0069 absorbed into DEC-0071.
3. **INI-0014 dependency health**: `licence` and `audit` are capabilities (DEC-0070 absorbed).
4. **INI-0016 editors and agents**: MCP, compat mode, then the LSP spike.

The first missions are the model and the diagnostic type (MIS-0093 and MIS-0092, in parallel), with the hook dispatcher (MIS-0090) and the hygiene rules (MIS-0091) running beside them: neither depends on the model (Q-C5).

## 11. Open questions for the owner (answered 2026-12-05 by the owner's delegation, the recommended option of each)

1. **Q-C1 Vocabulary or pass-through.** Answered: common settings per capability plus a native escape hatch.
2. **Q-C2 Several engines per capability.** Answered: one engine per capability and project for now; a list later if a use appears.
3. **Q-C3 Strictness.** Answered: a warning until 2027-03-01 like the other base rules.
4. **Q-C4 GPL engines run as separate processes.** Answered: allowed in non-default engines of a layer, with a note, after the owner's review of the licence in the mission that adds them; never a default.
5. **Q-C5 Order.** Answered: capabilities first, the dispatcher and the hygiene rules in parallel.
6. **Q-C6 First engines.** Answered by the owner and the benchmark: Rust with rustfmt, clippy and cargo-nextest; TypeScript with oxlint, oxfmt and vitest, Prettier as the second `format` engine that proves the swap (Biome stays a candidate).
7. **Q-C7 Editor and AI surfaces.** Answered: MCP, then compat mode, then an LSP spike.

## 12. Benchmarks that choose the fast engines

Run on 2026-12-05 by the design thread, in the cloud container of the session (4 cores, 15 GiB, Node 22.23.5, Rust 1.93.0 as `rust-toolchain.toml`). Scripts and raw outputs are not committed; the method is stated so that a mission can repeat it. "Cold" is the first run of a command, "warm" the median of the next five. Both include process start, which is what a hook pays. The cache of Codebase makes an unchanged run free whatever the engine (section 7), so these numbers are what a **changed** project pays.

### 12.1 TypeScript, on two real repositories

Shallow clones (depth 1) of `vitejs/vite` and `vuejs/core` at their default branch on the benchmark date; the files measured are `packages/` and `scripts/` (about 480 to 495 source files each; the tools also count JSON and others). Tools installed with npm, exact versions: oxlint 1.96.0, oxfmt 0.81.0, Biome 2.6.10, ESLint 10.16.0 with typescript-eslint (`recommended`, no type-aware rules), Prettier 3.10.2.

| Job | Repository | oxlint / oxfmt | Biome | ESLint / Prettier |
| --- | --- | --- | --- | --- |
| lint | vite | 0.06 s | 0.28 s | 3.57 s |
| lint | vue-core | 0.07 s | 0.33 s | 5.95 s |
| format check | vite | 0.14 s | 0.18 s | 4.32 s |
| format check | vue-core | 0.15 s | 0.22 s | 6.66 s |

Reading it: oxlint is about 4.5 times faster than Biome and 55 to 85 times faster than ESLint; oxfmt is about 1.3 to 1.5 times faster than Biome and 30 to 45 times faster than Prettier. The gap to Biome is small in absolute terms (0.1 to 0.25 s), and process start is most of oxfmt's time (its own timer says 44 ms for 743 files). Against ESLint and Prettier the gap is an order of magnitude and decides the matter for a hook.

What these numbers do not say: the rule sets differ (oxlint enables 111 of its 886 rules by default, mostly the `correctness` group; Biome its recommended set; typescript-eslint its recommended set), so finding counts are not comparable and are not given; type-aware linting (oxlint's type-aware mode, `typescript-eslint` with type information) and `tsc` were not measured; rule coverage against a project's real ESLint config was not measured, and a repository that depends on ESLint plugins will not move. A mission that adds the engines must measure coverage on the corpus before the default is `recommended` (MIS-0101).

**Formatter compatibility.** 462 files and 165,403 lines of `vue-core/packages`, first formatted with Prettier 3.10.2 (no config), then re-formatted by each tool with an equivalent configuration (width 80, semicolons, double quotes, trailing commas `all`, 2 spaces): oxfmt changes 24 files (217 lines), Biome 46 files (773 lines). That is 0.13 % and 0.47 % of the lines. Without an equivalent configuration oxfmt's defaults differ from Prettier's (370 of 462 files changed), so a swap needs the settings of `[capabilities.format]` to be mapped carefully, which is the point of the adapter.

**Observed adoption.** The `vite` tree at the benchmark date has an `oxlint.config.ts` and its 743 files pass `oxfmt --check` with no config, which is consistent with the Vite project using the Oxc tools itself (an inference from the tree, not from a statement by the project). oxfmt is at version 0.81.0, below 1.0: an engine of `format` may change its output between releases, so the adapter's certified range (section 4) must be tight, and Prettier is kept as the second engine of `format` for the swap and as the fallback.

### 12.2 TypeScript tests: Vitest and Jest on a synthetic suite

100 files of 20 trivial tests each (2,000 tests), vitest 5.1.2, jest 30.5.2 with `@swc/jest` 0.2.39. This measures start and per-file overhead only; it says nothing of real test bodies.

| Runner | Time (warm median) |
| --- | --- |
| vitest, default (isolated workers per file) | 3.91 s |
| vitest, `--no-isolate` | 0.65 s |
| jest with `@swc/jest` | 1.21 s |

Vitest is the fastest of the three only without isolation, and it prints that advice itself. Isolation protects a file from the state another file left behind, so the adapter keeps it on by default and exposes `isolate = false` as a setting for projects that choose speed. Vitest stays the first TypeScript `test` engine because it shares the Vite config that a Vite project already has, which a test runner with its own transform does not.

### 12.3 Rust, on this repository

460 Rust files, 158,637 lines, 21 crates, 2,123 tests.

| Job | Time |
| --- | --- |
| `cargo fmt --all -- --check` (rustfmt 1.8.0) | 1.8 s |
| `rustfmt --check` on 3 files (a hook on a small commit) | 0.29 s |
| `cargo clippy --workspace --all-targets --locked` (0.1.93), empty target directory | 35.9 s |
| the same, nothing changed | 0.26 s |
| the same, after touching `codebase-model/src/lib.rs` | 5.6 s |
| `cargo test --workspace`, build warm (two runs) | 245 s, 256 s |
| `cargo nextest run --workspace` 0.9.152, build warm (two runs) | 169 s, 173 s |
| test build alone (`cargo test --no-run`, empty test profile) | 104 s |

Both test runners fail the same test, `xtask::j2 lint_selftest_passes`, in this container; it was not investigated and is not attributed to either runner. nextest is about 1.45 times faster than `cargo test` on this suite (31 % less time) and runs the same tests; it does not run doctests, which `cargo test` does, so a repository with doctests needs a second step.

rustfmt and clippy have no mainstream replacement for Rust, so they stay the engines. dprint was named by the owner as an alternative: it is not benchmarked because, as far as I could find, it has no Rust formatter of its own (verify before closing the question). The benchmark that matters for Rust is therefore clippy, which is the slow part of the commit path (36 s cold, 5.6 s after a change to a core crate): Codebase's cache and the `fast` speed class decide that clippy runs at pre-push, not pre-commit, unless the project asks otherwise.

### 12.4 What is chosen

| Capability | Rust | TypeScript |
| --- | --- | --- |
| `format` | rustfmt | oxfmt, with Prettier as the second engine (the swap proof) |
| `lint` | clippy | oxlint |
| `test` | cargo-nextest | vitest |
| `secrets` | gitleaks, Betterleaks by spike | the same |

These are the recommended engines of the first layers, not a lock: a repository changes one line of its contract to choose another (DEC-0071).
