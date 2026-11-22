# 10. Developer experience

## 1. The first ten minutes

Target: a developer who has never heard of Hallmark has a conformant repository and a first task run in under ten minutes, on macOS, Linux or Windows, without reading docs beyond the README.

| Minute | Step | What must be true |
| --- | --- | --- |
| 0–1 | install | one command; prints the version and "next: `hallmark new my-repo`" |
| 1–3 | `hallmark new` | ≤ 6 questions, all with defaults; works offline after the first layer fetch |
| 3–4 | `hallmark check` | green on a fresh repo; under 1 s |
| 4–6 | break something, `check` | the error says what, why, how to fix, links the docs; `--fix` fixes it |
| 6–8 | `hallmark add package core --lang ts` | the new project passes check immediately |
| 8–10 | `hallmark run test` | runs with the pinned toolchain (downloaded, verified) |

### Transcript: install and new

```text
$ curl -fsSL https://<domain>/install.sh | sh
Downloading hallmark 0.9.3 for darwin-arm64… verified (minisign, GitHub attestation)
Installed to ~/.local/bin/hallmark
Next: hallmark new my-repo

$ hallmark new my-repo
Shape                    › simple  (polyglot-monorepo, rust-workspace, cli-tool, agent-skill)
Languages                › ts
Licence                  › Apache-2.0
Security contact (URL)   › https://example.org/security
Commit convention        › conventional
CI                       › github
Created my-repo/ from base@3.3.0 + ts@2.1.0 (24 files). Answers in .hallmark/answers.toml.
  ✓ hallmark check: conform (28 rules)
Next: cd my-repo && git init && hallmark run test
```

### Transcript: first failure

```text
$ rm SECURITY.md && hallmark check
✗ required-files  SECURITY.md is missing                                   [base]
    why   The base layer requires a security policy so that vulnerabilities are reported privately.
    fix   hallmark check --fix   (recreates it from the layer, with your security contact)
    docs  https://<domain>/r/required-files

1 error, 0 warnings · 28 rules · 0.18 s
exit 1
```

### Transcript: run

```text
$ hallmark run test
Installing node 24.21.0 (darwin-arm64)… verified (sha256 from hallmark.lock, PGP nodejs-release-keys)
Installing bun 1.4.3… verified (sha256)
 ✓ packages/core#typecheck   1.9s
 ✓ packages/core#test        2.4s
2 tasks · 0 cached · 4.4s · summary: hallmark explain run last
```

## 2. Command surface

Nouns are the model; verbs are consistent. One level of subcommand, except for nouns with several verbs.

| Command | Does |
| --- | --- |
| `hallmark new <dir>` | create a repository from a shape |
| `hallmark init` | adopt an existing repository (04 §10) |
| `hallmark add <kind> <name>` | add a project |
| `hallmark check [--fix] [--staged] [--affected] [--format text\|json\|sarif\|github]` | certify |
| `hallmark explain <rule\|finding\|task\|hash\|config <path>\|run last>` | explain anything |
| `hallmark update [--to <layer@ver>] [--dry-run] [--continue\|--abort]` | evolve |
| `hallmark check-update` | exit codes 0/10/11 |
| `hallmark status [--org <org>]` | one repo, or the fleet |
| `hallmark run <target...> [--affected] [--dry=json] [--summarize] [--shard i/n]` | execute |
| `hallmark watch <target...>` | |
| `hallmark exec -- <cmd>` | run a command with the pinned toolchains |
| `hallmark tool add\|list\|outdated\|remove` · `hallmark setup` · `hallmark install --frozen` | toolchains |
| `hallmark cache stats\|gc\|verify\|clean` | store |
| `hallmark rules test\|list` | self-tests, catalogue |
| `hallmark fleet update` | bot mode |
| `hallmark doctor [--network] [--deep]` | environment diagnosis |
| `hallmark workspace --json` | the model (for Jig, Bench, scripts) |
| `hallmark mcp` | MCP server over stdio (§8) |
| `hallmark lsp` | language server (tier 2) |
| `hallmark completions <shell>` · `hallmark self update` · `hallmark telemetry` · `hallmark migrate` | utilities |

Rules for naming: verbs are imperatives; `--dry-run` for commands that write files, `--dry=json` for `run` (turbo's spelling [T2], kept because users know it); `--json` everywhere output is structured, with a versioned schema; no command prompts when stdin is not a TTY (errors instead, naming the flag to pass).

## 3. Configuration ergonomics

- One file for the repo (`hallmark.toml`), one for the user (`~/.config/hallmark/config.toml`: resources, mirrors, telemetry), environment variables `HALLMARK_*` for CI. Precedence: flag > env > user config > repo contract > layers.
- `hallmark explain config tasks.test@packages/sdk` shows the effective value with provenance (02 §6).
- No YAML. No JavaScript config. TOML only, with a JSON Schema.
- Error on unknown keys with a "did you mean" (Damerau-Levenshtein ≤ 2).

## 4. Error message standard

Every error and finding has:

1. **a code**: `HMK-<area><nn>` (01xx contract, 02xx model, 03xx rules, 04xx update, 05xx toolchains, 06xx engine, 07xx affected/vcs, 08xx sandbox, 09xx secrets/trust, 10xx remote/CI);
2. **what** (one line, the subject first: "`packages/sdk` depends on `apps/console`");
3. **why** (the rule or invariant, one line);
4. **how to fix** (a command, an edit, or both);
5. **docs link**: `https://<domain>/e/HMK-0211` (short, stable);
6. **location** when there is one (file:line:col), clickable in terminals that support OSC 8 hyperlinks.

Jig's CLI states the same rule ("Errors say what failed, why, and the command that fixes it" [I3]); Fonderie's AGENTS.md wants "the error and its cause on one line" for script output [I2]. Both are met: the first line is self-sufficient, details follow.

```text
error[HMK-0211]: packages/sdk depends on apps/console
  --> packages/sdk/package.json:14:5
   |
14 |     "@forgeron/console": "workspace:*",
   |     ^^^^^^^^^^^^^^^^^^^ an app is deployed, never imported (rule apps-are-leaves, layer base)
   = fix: move the shared code to packages/ and depend on it instead
   = docs: https://<domain>/e/HMK-0211
```

Rendering with miette-style diagnostics (miette 7.6.0, last release 2025-04 [X70]: slow cadence, Bench need BN-11 against `annotate-snippets`, used by rustc; background knowledge, **unverified** for current versions).

## 5. `--explain`

`hallmark explain` is the single entry point for "why":

```text
$ hallmark explain run last --task packages/sdk#test
packages/sdk#test  MISS  key 41ab…  (previous run: 9c1e…, 3 h ago, worktree feat-x)
first difference: input packages/sdk/src/index.ts  digest 7f02… → 1d9a…
also changed:     dep key packages/manifest#build (input packages/manifest/src/schema.ts)
not hashed:       HOME, PATH, TERM (pass-through); timeout; resources
```

```text
$ hallmark explain rule templates-public-api-only
Layer forgeron-tools@1.2.0 · level 1 (deps.rule) · severity error · locked: no
Denies edges from kind:template to npm:@forgeron/runtime, npm:@forgeron/compiler, npm:@forgeron/manifest.
Why: a template is a tool like any other: it only sees the public API.
Fixtures: rules/templates-public-api-only/{pass,fail}
Applies to 3 projects here: templates/crm, templates/dashboard, templates/inventory
```

## 6. Shell completions

`hallmark completions bash|zsh|fish|powershell|elvish` (clap_complete). Dynamic completion of project ids, task names and rule ids via a hidden `hallmark __complete` command reading the model (fast path: contract only, no file walk).

## 7. Editor integration

- **Tier 1**: JSON Schema for `hallmark.toml` (taplo / Even Better TOML), published on SchemaStore once the name is final.
- **Tier 2**: `hallmark lsp`: diagnostics from `check --contract` and from rules on manifests (a forbidden edge underlined in `package.json`), completions, hover with provenance, code actions from fixes.
- No VS Code-specific extension until the LSP is stable; then a thin extension that starts the LSP and offers "Run task" CodeLens.

## 8. Agents and MCP

The owners build with agents; Hallmark should be the most agent-legible tool in the repo.

- `hallmark mcp` exposes, over stdio, read-mostly tools: `workspace_model` (projects, kinds, edges), `check` (findings as structured data), `explain` (rule, finding, task), `plan` (`--dry=json`), `affected`, `add_project` (with dry-run first), `fix` (returns the edit list; applying it is the agent's normal file edit, so the agent's own permission system governs writes). No tool runs arbitrary tasks by default; `run_task` exists behind `[agents] mcp_allow_run = true`. Built on rmcp 3.11.0 (the official Rust SDK [X70]; repository licence reported as NOASSERTION by GitHub's API [X69], to verify before adopting: BN-10).
- Every finding's `fix` text is written for an agent as much as for a human: a command or a precise edit, never "consider".
- `AGENTS.md` generated by the base layer contains a short Hallmark section: "run `hallmark check` after creating or moving a project; `hallmark explain <code>` for any error". Jig's `jig brief` region coexists (04 §4).

## 9. Migration paths

| From | Command | What it does | What it cannot |
| --- | --- | --- | --- |
| moon | `hallmark import moon` | `.moon/workspace.yml` globs → kinds; `.moon/tasks/*.yml` + `moon.yml` → `[tasks]` with `for` selectors; `.prototools` → `[toolchain]`; `constraints` → `deps.rule` | moon's implicit inputs (greedy default [M2]) become explicit globs, printed for review |
| proto | part of the above | `.prototools` pins | WASM plugins (manual manifest) |
| Turborepo | `hallmark import turbo` | `turbo.json` tasks → `[tasks]`; `dependsOn: ["^build"]` → `needs`/`^:outputs`; `env` → `[env] hashed`; `boundaries` tags → `deps.rule` | turbo's default "all tracked files" inputs → explicit, reviewed |
| Nx | `hallmark import nx` (tier 4) | `project.json` targets, `namedInputs` → named file sets | inferred plugin targets |
| Copier | `hallmark import copier` | `.copier-answers.yml` → answers; `copier.yml` questions → `layer.toml` questions; Jinja templates mostly as is | Copier extensions, command migrations (→ `trust = "exec"`) |
| cruft/cookiecutter | via Copier path | | |
| repolinter | `hallmark import repolinter` | file-existence and content rules → L1 | axioms |
| mise | `mise.toml` `[tools]` → `[toolchain]` | | mise tasks (later) |

Each importer writes a report of what it could not translate, and the result passes `hallmark check --contract`.

## 10. Documentation structure

Diátaxis-shaped (tutorials, how-to, reference, explanation):

```text
docs/
  start/            10-minute tutorial, adopt an existing repo, CI setup
  how-to/           write a rule, write a layer, run a policy repo, update a fleet, migrate from moon/turbo/copier
  reference/        hallmark.toml (generated from the schema), CLI (generated from clap), rules catalogue
                    (generated from rule metadata + fixtures), error codes (generated), JSON output schemas
  explain/          the contract, hashing spec, trust model, why no macOS sandbox, telemetry
```

Generated reference pages come from the same metadata the binary uses (rule docs, error codes), so docs cannot drift from behaviour; a check in Hallmark's repo fails if a code has no page.

## 11. Accessibility of terminal output

- Never colour alone: symbols (✓ ✗ ! i) and words.
- `NO_COLOR`, `--color=never`; `--plain` (no spinners, no cursor movement, no box drawing) for screen readers and log capture; automatic when `TERM=dumb` or not a TTY.
- No animation faster than 4 Hz; spinners stop when output is piped.
- Errors fit in 100 columns; long paths wrap rather than truncate.
- Exit codes documented and stable (03 §6).

## 12. `hallmark doctor`

```text
$ hallmark doctor
hallmark   0.9.3 (pinned 0.9.3 by hallmark.toml)               ✓
git        2.51.0, repo is not shallow, no sparse checkout        ✓
store      ~/.local/share/hallmark  6.2 GiB / 10 GiB, writable    ✓
rustup     1.29.0; cargo → ~/.cargo/bin/cargo (rustup proxy)      ✓
           toolchain 1.93.0 from rust-toolchain.toml installed    ✓
node       24.21.0 from store                                     ✓
bun        1.4.3 from store                                       ✓
gitleaks   missing → hallmark setup                               ✗
network    github.com ✓  nodejs.org ✓  proxy: none  CA: system
resources  memory 24 GiB (75 % of 32), heavy slots 1, cpus 10
telemetry  off
1 problem. Fix: hallmark setup
```

`doctor --deep` adds the differential checks (cargo metadata vs manifest parser), observe-mode availability (ptrace scope, Landlock ABI), and prints a redacted bundle for bug reports.

## 13. Transcript: update with conflict, then status

```text
$ hallmark check-update
base 3.2.0 → 3.3.0 available (minor). jig 1.0.0 → 1.1.0 available (minor).
exit 10

$ hallmark update
  created   SUPPORT.md
  updated   .github/workflows/check.yml
  conflict  CONTRIBUTING.md (lines 12–18)
  kept      README.md (seeded)
1 conflict. Resolve, then `hallmark update --continue`. Undo: `hallmark update --abort`.

$ $EDITOR CONTRIBUTING.md && hallmark update --continue
✓ updated to base 3.3.0, jig 1.1.0 · hallmark check: conform
```

## 14. Transcript: affected in CI with sharding

```text
$ hallmark run check --affected --base origin/main --shard 2/4
affected: 7 projects (3 changed, 4 dependents) · 19 tasks · shard 2/4 has 5 tasks (est. 41s)
 ✓ packages/manifest#typecheck  1.1s
 ✓ packages/sdk#typecheck       (cached, remote)  
 ✓ packages/sdk#test            6.8s
 ! packages/flow#test           flaky: failed attempt 1, passed attempt 2 (11.0s)
 ✓ templates/crm#typecheck      3.2s
5 tasks · 1 cached · 1 flaky · 22.1s
```

## 15. Decisions of this file

1. **Error standard: code, what, why, fix, docs, location; first line self-sufficient** (DEC-0039).
2. **One `explain` command for rules, findings, tasks, hashes, config and runs.**
3. **MCP server read-mostly; writes go through the agent's own edit tools** (DEC-0034).
4. **Importers for moon, Turborepo, Copier, repolinter, mise; Nx later.**
5. **Docs generated from the same metadata as the binary.**
6. **Accessibility defaults: no colour-only meaning, `--plain`, automatic plain mode off-TTY.**
