+++
id = "RES-0001"
title = "How existing systems model a duty and the tool that fulfils it"
status = "current"
kind = "survey"
checked = "2026-12-07"
feeds = ["DEC-0082", "DEC-0083", "DEC-0084"]
+++

## Question

How do Trunk, qlty, MegaLinter, pre-commit, treefmt, rules_lint, Pants, Nx, moon, mise, devcontainer Features, Dagger, reviewdog, LSP and SARIF describe a repository duty, the tool behind it, its output and its pinning, and what do none of them do?

## Findings


Research for Codebase: one contract per repository, pinned tools, repository duties (format, lint, typecheck, test, secrets, licences, dependency audit), normalised output, swappable tools.

Method and dating. Every source below was fetched on **2026-12-07** from the default branch of the tool's own repository (raw GitHub files) or from its official documentation site, unless stated otherwise. Version numbers quoted are those present in the file on that date; they move daily and are only illustrations. A claim marked **(unverified)** was not confirmed in a primary source during this research. GitHub's code-search API was not available to this session for some repositories, so a few internals (noted) could not be checked.

---

### 1. Per-system findings

#### 1.1 Trunk Check (trunk-io/plugins)

1. **Vocabulary.** `tools` (an installable binary with `shims`), `downloads` (per-OS/CPU URLs), `runtimes` (python, node, go, java...), `lint.definitions` (a *linter*), each with `commands` (named `lint`, `format`, `fix`...). A command that rewrites files is `formatter: true`, `output: rewrite`. Linters are distributed through `plugins.sources` (git repos at a `ref`).
2. **Integration is data (YAML) plus optional parser scripts.** Excerpt, `linters/ruff/plugin.yaml` (https://github.com/trunk-io/plugins/blob/main/linters/ruff/plugin.yaml):
   ```yaml
   tools:
     definitions:
       - name: ruff
         runtime: python
         package: ruff
         shims: [ruff]
         known_good_version: 0.14.3
   lint:
     definitions:
       - name: ruff
         commands:
           - name: lint
             version: ">=0.6.0"          # command variant chosen by tool version
             files: [python, python-interface, jupyter]
             run: ruff check --cache-dir ${cachedir} --output-format json ${target}
             output: sarif
             parser:
               runtime: python
               run: python3 ${cwd}/ruff_to_sarif.py 0
             batch: true
             success_codes: [0, 1]
           - name: format
             output: rewrite
             run: ruff format ${target}
             formatter: true
             enabled: false
         direct_configs: [ruff.toml]
         affects_cache: [pyproject.toml, setup.cfg, tox.ini]
         issue_url_format: https://docs.astral.sh/ruff/rules/#{}
         version_command:
           parse_regex: ruff ${semver}
           run: ruff --version
   ```
   Binary downloads are declared per platform (`linters/shellcheck/plugin.yaml`: `downloads: - name: shellcheck ... url: https://github.com/koalaman/shellcheck/releases/download/v${version}/shellcheck-v${version}.${os}.${cpu}.tar.xz`).
3. **Output normalisation.** Declared per command by `output:`. Values seen across 19 sampled plugin files: `sarif`, `sarif_uri`, `rewrite`, and tool-named built-in parsers (`eslint`, `mypy`, `shellcheck`, `clippy`, `golangci_lint`, `hadolint`, `markdownlint`, `actionlint`, `taplo`). A tool without SARIF gets either a CLI-embedded parser or a `parser:` script that converts to SARIF. So the internal pivot is SARIF-shaped. Trunk's docs page on output formats requires sign-in and could not be read; other output kinds documented there (e.g. regex, pass/fail) are **(unverified)**.
4. **Portable config/rules.** No. Each linter reads its own native config (`direct_configs`); Trunk only knows which files affect caching.
5. **Pinning/installation.** `trunk.yaml` pins the CLI (`cli: version: 1.25.0` in the plugins repo's own `.trunk/trunk.yaml`), plugin sources by git `ref` (`ref: v1.2.1`), runtimes (`python@3.12.2`) and each linter (`ruff@<version>`). Trunk installs hermetically: language packages into managed runtimes, binaries from `downloads`. `known_good_version` is the catalogue's tested default.
6. **Right:** the cleanest separation seen of tool (install) / linter (duty) / command (mode: lint, format, fix) / output parser; version-ranged command variants handle CLI changes across tool versions; formatters are just commands with `output: rewrite`. **Wrong:** "linter" is the only duty noun (formatting, security scanning and typechecking are all "linters"); proprietary CLI; the parser zoo leaks into the CLI binary; config stays tool-specific.

#### 1.2 qlty (qltysh/qlty)

1. **Vocabulary.** `plugin` (one tool), `drivers` (named modes: `lint`, `format`...), `driver_type = "formatter"`, `sources` (repos of plugin definitions), `issue` with `level` and `category`, `[[triage]]`, `mode` (`block`, `comment`, `monitor`, `disabled`).
2. **Integration is data (TOML) plus a Rust parser compiled into the CLI.** Docs: "Each plugin consists of two components: 1. A plugin definition in a TOML configuration file 2. A results parser implemented in Rust" (https://docs.qlty.sh/cli/concepts/plugins.md). Excerpt, `qlty-plugins/plugins/linters/ruff/plugin.toml` (https://github.com/qltysh/qlty/blob/main/qlty-plugins/plugins/linters/ruff/plugin.toml):
   ```toml
   [plugins.definitions.ruff]
   runtime = "python"
   package = "ruff"
   file_types = ["python"]
   latest_version = "0.14.6"
   known_good_version = "0.14.6"
   version_command = "ruff version"
   config_files = ["ruff.toml"]

   [plugins.definitions.ruff.drivers.lint]
   script = "ruff check --exit-zero --output-format json --output-file ${tmpfile} ${target}"
   output = "tmpfile"
   output_format = "ruff"
   batch = true

   [plugins.definitions.ruff.drivers.format]
   script = "ruff format ${target}"
   output = "rewrite"
   driver_type = "formatter"
   ```
   Inconsistency to note: the docs example uses `output_format = "sarif"` for ruff and then says "Gitleaks supports outputting results in the SARIF standard format", while the real plugin file uses the `ruff` JSON parser.
3. **Output normalisation.** Own issue model, fed by SARIF where the tool supports it, otherwise by a named Rust parser. Normalised fields include `level` (`unspecified`, `fmt`, `low`, `medium`, `high`) and `category` (`bug`, `vulnerability`, `structure`, `duplication`, `security_hotspot`, `performance`, `documentation`, `type_check`, `style`, `anti_pattern`, `accessibility`) (https://docs.qlty.sh/cli/qlty-toml.md). The exact internal schema of the issue type was not read **(unverified)**.
4. **Portable config/rules.** Tool config stays native. But `[[triage]]` is a tool-independent post-processing layer: match on `plugins`, `levels`, `rules`, file patterns; set `level`, `category`, `mode`. This is the closest thing to portable *policy* (not portable rules) in any system surveyed.
5. **Pinning.** `[[plugin]] name = ... version = "15.10.3"` in `.qlty/qlty.toml`; installs via the declared runtime/package. Plugin authoring by third parties is not open yet: "We will eventually be opening the plugin system up completely" (https://docs.qlty.sh/cli/developing-plugins.md).
6. **Right:** severity and category normalised across tools; triage/mode separates "what was found" from "what we do about it" (block, comment, monitor). **Wrong:** parsers compiled into the CLI means a new tool needs a CLI release; plugins closed to outsiders; no portable rule identity.

#### 1.3 MegaLinter (oxsecurity/megalinter)

1. **Vocabulary.** `descriptor` (one per language/format/tooling area: `descriptor_type: language`), `linters` inside it (formatters are linters with `is_formatter: true`), `flavors` (pre-built images: `cupcake`, `python`, `formatters`...), `reporters` (SARIF, console, text, PR comments), `activation_rules`.
2. **Integration is data (YAML descriptors) plus optional Python classes.** Excerpt, `megalinter/descriptors/python.megalinter-descriptor.yml` (https://github.com/oxsecurity/megalinter/blob/main/megalinter/descriptors/python.megalinter-descriptor.yml):
   ```yaml
   descriptor_id: PYTHON
   descriptor_type: language
   linters:
     - linter_name: ruff
       name: PYTHON_RUFF
       can_output_sarif: true
       cli_lint_mode: list_of_files
       supported_cli_lint_modes: [file, list_of_files, project]
       cli_config_arg_name: "--config"
       cli_lint_fix_arg_name: "--fix"
       cli_lint_errors_count: regex_number
       cli_lint_errors_regex: "Found ([0-9]+) error"
       config_file_name: ".ruff.toml"
       linter_spdx_license: MIT
       linter_rules_url: https://docs.astral.sh/ruff/rules/
       linter_rules_inline_disable_url: https://docs.astral.sh/ruff/linter/#error-suppression
       install:
         dockerfile:
           - |-
             # renovate: datasource=pypi depName=ruff
             ARG PIP_RUFF_VERSION=0.17.6
         pip:
           - ruff==${PIP_RUFF_VERSION}
   ```
   Others use a Python `class: PylintLinter` for special behaviour. The descriptor also carries `common_linter_errors` (regex to known misconfiguration messages with remedies).
3. **Output.** Per-linter console/text logs; error counts are often scraped by regex. A `SARIF_REPORTER` (beta, off by default) aggregates per-linter SARIF into `mega-linter-report.sarif`; "Only linters able to handle SARIF will provide output in the aggregated SARIF file" (https://github.com/oxsecurity/megalinter/blob/main/docs/reporters/SarifReporter.md).
4. **Portable config/rules.** No; each linter has its native config file, located in a shared `LINTER_RULES_PATH`. Style choice between tools is a variable (`PYTHON_DEFAULT_STYLE: ruff|black`), which is a primitive form of "one duty, several interchangeable tools".
5. **Pinning.** Versions pinned in the descriptor as Docker `ARG`s, kept current by Renovate comments; installed at image build time. A user pins the MegaLinter image tag, not individual tools.
6. **Right:** the richest *metadata* per tool (licence SPDX, rules URL, inline-disable URL, config arg, fix arg, lint modes, known errors); explicit lint modes (file / list_of_files / project). **Wrong:** tool versions are bound to the image release; the Docker monolith; error counting by regex; SARIF only partial.

#### 1.4 Super-Linter (super-linter/super-linter)

1. **Vocabulary.** "linters and formatters", per-language environment variables `VALIDATE_<LANG>_<TOOL>`, `FIX_<LANG>`, `<LANG>_<TOOL>_CONFIG_FILE`, `LINTER_RULES_PATH` (https://github.com/super-linter/super-linter/blob/main/README.md).
2. **Integration is code** inside the image (shell scripts and Dockerfile); the user surface is environment variables only, e.g. `VALIDATE_PYTHON_RUFF: true`, `PYTHON_RUFF_CONFIG_FILE: .ruff.toml`.
3. **Output.** Native tool output; with `SAVE_SUPER_LINTER_OUTPUT` "Most outputs are in JSON format"; a Markdown summary and PR comment. No SARIF aggregate found in the README.
4. **Portable config.** No.
5. **Pinning.** Pin the image (`super-linter/super-linter@v9.x.y` or a commit SHA). The README warns that short tags (`v9`, `slim-v9`) and `latest` are mutable; tool versions are listed in `linterVersions.txt` as a release asset.
6. **Right:** zero-config onboarding; honest about mutable tags; publishes the tool version manifest. **Wrong:** no tool abstraction at all; one tool per variable name; cannot upgrade one tool independently.

#### 1.5 pre-commit (.pre-commit-hooks.yaml)

1. **Vocabulary.** `hook` (id, name, entry, language), `repo` + `rev`, `stages` (git hook stages), `language` (how to install), `types`/`files` (file selection).
2. **Integration is data (YAML) published by the tool's repo.** Excerpt (https://github.com/pre-commit/pre-commit-hooks/blob/main/.pre-commit-hooks.yaml):
   ```yaml
   -   id: check-ast
       name: check python ast
       description: simply checks whether the files parse as valid python.
       entry: check-ast
       language: python
       types: [python]
   ```
   Contract: "The hook must exit nonzero on failure or modify files" (https://github.com/pre-commit/pre-commit.com/blob/main/sections/new-hooks.md).
3. **Output.** None: pass/fail and file modification, plus raw text.
4. **Portable config.** No (`args` are tool-specific).
5. **Pinning.** `rev:` (a git tag or SHA) in `.pre-commit-config.yaml`; pre-commit builds an isolated environment per `language` (python, node, golang, rust, docker, docker_image, conda, ...) and supports `additional_dependencies` and `language_version`.
6. **Right:** the integration descriptor lives in the *tool's own repository* (publisher-maintained); tiny, stable contract; the `language` installer abstraction. **Wrong:** binary outcome only; no notion of duty; tied to git hook stages; `rev` pins the hook repo, which is not always the tool version (mirror repos exist for that reason).

#### 1.6 treefmt (numtide/treefmt)

1. **Vocabulary.** "formatter multiplexer"; `[formatter.<name>]` with `command`, `options`, `includes`, `excludes` (https://github.com/numtide/treefmt/blob/main/README.md).
2. **Integration is data (TOML)** plus a **contract the tool must meet** rather than an adapter: the Formatter Specification (https://github.com/numtide/treefmt/blob/main/docs/site/reference/formatter-spec.md): CLI form `<command> [options] [...<files>]`; MUST process given files; MUST write changes back and MUST NOT write unchanged files; MUST exit nonzero on error; SHOULD be idempotent; SHOULD be path-agnostic, else implement the stdin spec. "If the formatter you would like to use doesn't comply with the rules, it's often possible to create a wrapper script."
   ```toml
   [formatter.rust]
   command = "rustfmt"
   options = ["--edition", "2018"]
   includes = ["*.rs"]
   ```
3. **Output.** None beyond changed files (diff/fail-on-change in CI).
4. **Portable config.** No.
5. **Pinning.** Not treefmt's job: "Before specifying the formatter in the config, make sure it's installed." Typically combined with Nix (treefmt-nix) **(treefmt-nix not checked in this session)**.
6. **Right:** defining the duty by a *behavioural contract* (files in, files rewritten, exit code), so any conforming tool plugs in with three lines. **Wrong:** formatting only; no install; no diagnostics.

#### 1.7 Bazel: aspect-build rules_lint

1. **Vocabulary.** "linters and formatters"; a linter is a Bazel **aspect** created by an "aspect factory function" (`lint_ruff_aspect`), formatters run via a `format` target; output groups `rules_lint_human` / machine reports; "Water Leak Principle" (lint changes only). The modules were renamed from `aspect_rules_lint` to `rules_lint` (README notice).
2. **Integration is code (Starlark).** Excerpt from `lint/ruff.bzl` docstring (https://github.com/aspect-build/rules_lint/blob/main/lint/ruff.bzl):
   ```starlark
   load("@rules_lint//lint:ruff.bzl", "lint_ruff_aspect")
   ruff = lint_ruff_aspect(
       binary = Label("@rules_lint//lint:ruff_bin"),
       configs = [Label("//:.ruff.toml")],
   )
   ```
   (The upstream docstring is missing a closing parenthesis after `ruff_bin"`.)
3. **Output.** Human report plus a machine report converted to SARIF (`parse_to_sarif_action`; the code notes ruff's own SARIF "prints absolute paths", so it parses JSON instead). Fixes are produced as patches. The Aspect CLI `aspect lint` prints findings and applies fixes.
4. **Portable config.** No; "Honors the same configuration files you use for these tools outside Bazel."
5. **Pinning.** Bazel modules; built-in binaries via `rules_multitool`, or a user-fetched per-platform binary aliased with `select()`.
6. **Right:** lint as cached, remote-executable actions; changed-lines scoping; lint *not* in BUILD files (attached to existing targets); SARIF + patch as outputs. **Wrong:** only meaningful inside Bazel; good DX needs the Aspect CLI; each tool needs Starlark code.

#### 1.8 Pants

1. **Vocabulary.** **backends** (`pants.backend.python.lint.ruff.check`), **goals** `lint`, `fmt`, `fix`, `check` (typecheck: "MyPy is run with the check goal, rather than lint"), **subsystems** (per-tool options), **resolves** (lockfiles for tools) (https://github.com/pantsbuild/pants/blob/main/docs/docs/python/overview/linters-and-formatters.mdx).
2. **Integration is code (Python plugin rules)**, plus since 2.x a data-ish escape hatch: the `code_quality_tool` target, "Configure a runnable to use as a linter, fixer or formatter" (https://github.com/pantsbuild/pants/blob/main/src/python/pants/backend/adhoc/code_quality_tool.py):
   ```python
   code_quality_tool(
       runnable=":flake8_req",
       execution_dependencies=[":config_file"],
       file_glob_include=["**/*.py"],
   )
   ```
3. **Output.** Per-tool text; success/failure per tool. No normalised diagnostic model found.
4. **Portable config.** No; but uniform *meta*-options for every tool: `args`, `config`, `install_from_resolve`, `requirements`, `--<tool>-skip`, `--lint-only=<tool>`.
5. **Pinning.** Tool lockfiles via resolves (`pants generate-lockfiles --resolve=flake8`); hermetic sandboxes.
6. **Right:** the duty is a **goal** (`lint`, `fmt`, `fix`, `check`, `test`), tools register under goals; `fmt` runs formatters *sequentially* piping results "for correctness" while `lint` runs in parallel; uniform per-tool options. **Wrong:** heavy plugin API; no output normalisation.

#### 1.9 Nx

1. **Vocabulary.** **targets/tasks**, **executors**, **plugins** that produce **inferred tasks** (`createNodes`, `createDependencies`), `targetDefaults`.
2. **Integration is code (TypeScript plugin) configured by JSON.** `nx.json`: `{ "plugin": "@nx/eslint/plugin", "options": { "targetName": "lint" } }`. "Nx plugins read the tool configuration and create tasks for you" (https://nx.dev/docs/concepts/inferred-tasks; https://nx.dev/docs/extending-nx/project-graph-plugins).
3. **Output.** None; terminal logs, cached.
4. **Portable config.** No.
5. **Pinning.** Via the JavaScript package manager (package.json versions).
6. **Right:** **inference from the tool's own config file** (presence of `eslint.config.js` creates a `lint` target); the *task name* is configurable and stable while the tool behind it varies; precedence inferred < `targetDefaults` < project config. **Wrong:** JS-centric; no semantic notion of "lint" beyond the name.

#### 1.10 moon (moonrepo)

1. **Vocabulary.** **toolchain** ("an internal layer for downloading, installing, and managing tools"), **tasks** with **types** Build / Run / **Test** — "Test - Task asserts code is correct... This includes linting, typechecking, unit tests" (https://github.com/moonrepo/moon/blob/master/website/docs/concepts/task.mdx), **targets** (`project:task`), WASM plugins.
2. **Integration is data (YAML tasks) and code (WASM toolchain plugins via Extism)** (https://moonrepo.dev/docs/guides/wasm-plugins, experimental).
3. **Output.** None.
4. **Portable config.** No.
5. **Pinning.** Via **proto**; versions in `.moon/toolchains.*` (full, partial or alias; "Full versions ... is preferred"); `MOON_TOOLCHAIN_FORCE_GLOBALS` to use system tools (https://github.com/moonrepo/moon/blob/master/website/docs/concepts/toolchain.mdx).
6. **Right:** installation is a separate layer from tasks; per-project override of toolchain versions. **Wrong:** "lint" is just a task name in a coarse "test" type; no diagnostics model.

#### 1.11 mise

1. **Vocabulary.** **tools**, **backends** ("the source mise installs a tool from"), backend identifiers `backend:name@version` (`github:BurntSushi/ripgrep@15`), **registry** short names, **tasks**, `mise.lock` (https://github.com/jdx/mise/blob/main/docs/dev-tools/backends/index.md).
2. **Integration.** Tools are data (`[tools]` in `mise.toml`); backends are code in mise (aqua, github/gitlab/forgejo, http/s3, conda, language package managers, vfox/asdf plugins). The current docs list a `packslip:` backend first (signed manifests); this is recent and was only seen in the docs **(not otherwise verified)**. Tasks are TOML or executable files, with `depends`.
3. **Output.** None.
4. **Portable config.** Not applicable.
5. **Pinning.** `mise.lock` "records the exact versions ... with download URLs and checksums where the backend provides them"; `mise install --locked` (https://github.com/jdx/mise/blob/main/docs/dev-tools/mise-lock.md). The docs rank backends by verifiability (registry recipe with checksums before language packages before plugins that run arbitrary code).
6. **Right:** the best *install* abstraction surveyed: one identifier grammar across sources, a lockfile with checksums, an explicit trust ordering of backends. **Wrong:** knows nothing about duties; tasks are untyped commands.

#### 1.12 devcontainer Features (containers.dev)

1. **Vocabulary.** **Feature** ("a self contained entity in a folder with at least a `devcontainer-feature.json` and `install.sh`"), **options**, `dependsOn`, `installsAfter`, OCI distribution (https://github.com/devcontainers/spec/blob/main/docs/specs/devcontainer-features.md).
2. **Integration is data (JSON manifest) + a shell script.**
   ```json
   { "options": { "optionIdGoesHere": {
       "type": "string", "description": "Description of the option",
       "proposals": ["value1", "value2"], "default": "value1" } } }
   ```
   Options become upper-case environment variables for `install.sh`; types are only `boolean` and `string`; `enum` (strict) vs `proposals` (suggested).
3. **Output.** Not applicable (install only).
4. **Portability.** A Feature is portable across images (any orchestrator implementing the spec).
5. **Pinning.** Feature references are OCI refs (`ghcr.io/user/repo/go:1`; `:latest` implied if omitted); a lockfile records `resolved` (OCI digest) and `integrity` (implemented, https://github.com/devcontainers/spec/blob/main/docs/specs/devcontainer-lockfile.md). The *tool* version is usually a Feature option (`version`), distinct from the Feature's own semver.
6. **Right:** a typed, documented options schema for an installable unit; two versions kept distinct (the installer's and the tool's); dependency ordering; OCI distribution with digests. **Wrong:** containers only; options limited to string/boolean; install scripts are imperative shell.

#### 1.13 Dagger modules

1. **Vocabulary (current docs, version selector shows 1.0-beta as default with 0.21 the latest stable listed).** **modules** (installed into a workspace via `dagger.toml`), **functions**, **checks** (`dagger check`), **generators**, **collections** (discovered units such as Go packages or ESLint projects), **settings**, module wiring by `dag://module/function` addresses (https://docs.dagger.io/using/checking, https://docs.dagger.io/config/module-wiring).
2. **Integration is code** (modules written with Dagger SDKs) installed and configured as data: `dagger module install dagger.io/js/eslint`; settings in `dagger.toml` under `[modules.eslint.settings]`. "The check is eslint/projects/lint ... Each project has a fix function that runs eslint --fix and returns the repaired source as a changeset" (https://docs.dagger.io/reference/modules/js/eslint). The exact SDK annotation that marks a function as a check was not read **(unverified)**.
3. **Output.** The `Check` API type has `assertion`, `pass`, `error`, `report: Directory` (https://docs.dagger.io/reference/api/check): pass/fail plus an opaque report directory; no diagnostic schema.
4. **Portable config.** No; settings are per module.
5. **Pinning.** Module sources by reference; containers inside. Specific lock mechanics **(unverified)**.
6. **Right:** *check* as a first-class verb distinct from *fix* (which returns a changeset rather than mutating) and *generate* (staleness checks); checks addressable by path globs (`dag://**/lint`); discovery of units. **Wrong:** pass/fail only; requires the Dagger engine; the 1.0 model is new and in beta.

#### 1.14 reviewdog and RDFormat

1. **Vocabulary.** Diagnostic, DiagnosticResult, `source`, `severity`, `code` (value, url), `suggestions` (range + replacement text), `related_locations` (https://github.com/reviewdog/reviewdog/blob/master/proto/rdf/reviewdog.proto).
2. **Integration.** reviewdog consumes tool output through `errorformat` patterns, checkstyle XML, SARIF, or RDFormat (`-f`), then reports to review systems.
3. **Format.** Protobuf-defined, JSON on the wire: `rdjsonl` (one Diagnostic per line, streamable) and `rdjson` (one result). Status in its README: "Proposed / Experimental", dated 2020-06-15 (https://github.com/reviewdog/reviewdog/blob/master/proto/rdf/README.md).
   ```json
   {"message": "<msg>", "location": {"path": "<file path>", "range": {"start": {"line": 14, "column": 15}}}, "severity": "ERROR"}
   ```
4. Its rationale against SARIF (2020): no streaming, `columnKind` lacks byte counts, spec "too big and complex (... 227 pages!)", most consumers support it partially.
5. Not applicable.
6. **Right:** a minimal, streamable diagnostic with suggestions; a cheap "lowest common denominator" for linters. **Wrong:** no rule metadata catalogue, no taxonomy, still experimental after years.

#### 1.15 LSP (Language Server Protocol 3.17)

1. **Vocabulary.** `Diagnostic` (range, `severity` 1-4: Error, Warning, Information, Hint; `code`, `codeDescription`, `source`, `message`, `tags`, `relatedInformation`, `data`), push (`publishDiagnostics`) and pull diagnostics, `CodeAction` with kinds (`quickfix`, `refactor.*`, `source`, `source.organizeImports`, `source.fixAll`), formatting / range formatting requests (https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/).
2. A protocol, not a manifest: tools implement a server.
3. The `Diagnostic` shape is the de facto lingua franca of editors (and RDFormat is visibly modelled on it).
4. Configuration is passed through `workspace/configuration` in tool-specific sections: not portable.
5. Not applicable.
6. **Right:** a universal, small diagnostic + fix vocabulary, and the separation *diagnose* / *code action* / *format* as three capabilities. **Wrong:** a long-running interactive protocol, file-at-a-time; not designed for batch CI runs or for rule catalogues.

#### 1.16 SARIF 2.1.0 (OASIS)

1. **Vocabulary.** `run` → `tool.driver` (`toolComponent` with `rules`, `version`, `semanticVersion`, `supportedTaxonomies`) → `results` (`ruleId`, `level` ∈ none/note/warning/error, `kind` ∈ notApplicable/pass/fail/review/open/informational, `locations`, `fixes`, `suppressions`, `fingerprints`, `partialFingerprints`, `baselineState`, `taxa`); `reportingDescriptor` (a rule: `id`, `name`, `shortDescription`, `helpUri`, `defaultConfiguration`, `relationships`, `deprecatedIds`); `taxonomies`; `invocations` (schema at https://github.com/oasis-tcs/sarif-spec/blob/main/sarif-2.1/schema/sarif-schema-2.1.0.json).
2. A results interchange format.
3. It *is* the normalisation target for Trunk, qlty (where available), MegaLinter's reporter, rules_lint, GitHub code scanning.
4. **Portable rules, partially:** SARIF can express that a tool's rule maps to an entry in a shared taxonomy (`taxonomies` + `reportingDescriptor.relationships`, e.g. to CWE), and `reportingConfiguration` (`enabled`, `level`, `parameters`) describes rule configuration — but only as *reported* facts, not as an input any tool reads.
5. Not applicable.
6. **Right:** the only standard with rule catalogues, fingerprints for baselines, suppressions, fixes and taxonomies. **Wrong:** big; batch-only; tools emit inconsistent subsets (rules_lint avoids ruff's SARIF because of absolute paths).

#### 1.17 Others (brief)

- **Buck2 BXL**: "a Starlark-based script that enables integrators to inspect and interact with the Buck2 graph", can run actions and output artifacts (https://buck2.build/docs/bxl/). A means to build lint integrations, not a lint model.
- **Earthly**: "Earthly is no longer actively maintained ... Earthly Cloud (including Satellites) was shut down on July 16th, 2025"; community fork EarthBuild (https://github.com/earthly/earthly README). Not a basis to build on.
- **devenv/Nix**: `git-hooks.hooks.<name>.enable = true`, `.package` override, `.settings` (https://devenv.sh/git-hooks/), via cachix/git-hooks.nix, generating a `.pre-commit-config.yaml` symlink. Tools pinned by the Nix input lock. Notable: typed `settings` per hook in Nix options, i.e. an options schema per tool, but still tool-specific.

#### 1.18 Pin drift observed

On the same day, three catalogues pin ruff differently: Trunk `known_good_version: 0.14.3`, qlty `known_good_version = "0.14.6"`, MegaLinter `PIP_RUFF_VERSION=0.17.6`. A catalogue's default is not the repository's pin; the repository must own its pins.

---

### 2. Cross-cutting synthesis

#### 2.1 Recurring concepts

| Concept | Names in use | Where |
|---|---|---|
| The thing a repository must have done | goal (Pants), task/target (Nx, moon, mise), check (Dagger, Trunk "Check"), hook (pre-commit), lint/fmt/fix (everyone) | all |
| The installable program | tool (Trunk, mise, moon), plugin (qlty), linter (MegaLinter), Feature (devcontainer), package/runtime | all |
| Where/how it is installed | backend (mise), runtime/download (Trunk), language (pre-commit), toolchain (moon), resolve (Pants), multitool (Bazel), Docker ARG (MegaLinter) | all |
| A mode of invoking the tool for a duty | command (Trunk), driver (qlty), lint mode (MegaLinter), goal registration (Pants), function/check/fix (Dagger) | catalogue tools |
| Output kind | `rewrite` vs diagnostics (Trunk, qlty), pass/fail (pre-commit, Dagger), SARIF/own | all |
| Finding | Diagnostic (LSP, RDFormat), result (SARIF), issue (qlty) | output layer |
| Rule | rule / code / ruleId / reportingDescriptor | output layer |
| Policy on findings | mode block/comment/monitor + triage (qlty), severity gate (aspect format `--severity`), Water Leak / changed-only (rules_lint, Super-Linter, Pants `--changed-since`) | policy layer |

#### 2.2 The layering they converge on

No single system has all of it, but together they converge on five layers:

1. **Install** (tool + version + source + checksum): mise backends + `mise.lock`; devcontainer Feature + lockfile; Trunk `downloads`; Pants resolves.
2. **Adapter** (how to call tool T for duty D, on which files, with which config files, batching, success codes, version-ranged variants): Trunk `commands`, qlty `drivers`, MegaLinter linter entries, pre-commit hook entries. Almost always **data**, with code only for parsers.
3. **Duty** (lint, format, fix, typecheck, test, scan...): Pants goals and Dagger check/fix/generate are the clearest; others reduce it to a task name.
4. **Result normalisation** (diagnostic + rule + fix, or rewrite, or pass/fail): SARIF as storage/exchange; LSP/RDFormat shape as the in-memory minimum.
5. **Policy** (what blocks, what is reported, baseline, changed-only, severity remapping): qlty `mode`/`[[triage]]`, rules_lint/aspect, Super-Linter `VALIDATE_ALL_CODEBASE`.

A useful extra rule from treefmt: define a duty partly as a **behavioural contract** a tool must satisfy (formatter: files in, rewrite only changed, nonzero on error, idempotent), with wrappers for non-conforming tools.

#### 2.3 Most widely understood terms

- **tool** (the program), **version**, **lockfile**: universal.
- **lint**, **format** (fmt), **fix**, **check**, **test**: universal as verbs/duty names. Pants adds **check** = typecheck; Dagger uses **check** generically; Trunk's product is "Check". "check" is therefore ambiguous; "typecheck" is unambiguous.
- **linter**, **formatter**: universal, but "linter" is overloaded by catalogue tools to mean "any integrated tool".
- **plugin**: widely used but means three different things (qlty: a tool integration; Nx/moon: code extending the runner; mise asdf/vfox: install code). Avoid as a core term.
- **backend**: understood in mise (install source) and Pants (a feature pack): ambiguous.
- **diagnostic** (LSP), **result/rule/level** (SARIF), **severity**: well understood for output.
- **task**: universally understood as "a named command in a runner" (Nx, moon, mise, Make-like tools) — a good name for the *executable unit*, not for the duty.

#### 2.4 Gaps no system fills

1. **Portable configuration across tools.** Every system leaves config native (`direct_configs`, `config_files`, `config_file_name`, "honors the same configuration files"). Swapping black for ruff format or eslint for biome means rewriting config by hand. Some tools ship their own migration commands (e.g. biome migrating from eslint/prettier — **(unverified in this session)**), but no orchestrator models it. Only cross-tool standards like EditorConfig cover a thin slice (indentation, line endings) **(EditorConfig not researched here)**.
2. **Portable rule identity.** No system maps "ruff F401" ≡ "flake8 F401" ≡ "pylint W0611" ≡ "eslint no-unused-vars" to a shared concept. SARIF's `taxonomies`/`relationships` mechanism could carry such a mapping, and security tools do this with CWE, but no catalogue of lint-rule equivalences was found.
3. **Portable suppressions.** Inline disables are tool syntax (MegaLinter merely links to each tool's `linter_rules_inline_disable_url`). Swapping a tool invalidates suppressions; baselines by SARIF fingerprints are the only tool-neutral alternative (qlty/aspect-style changed-lines scoping is another).
4. **Typed duties.** Apart from Pants (goals) and Dagger (check/fix/generate), the duty is just a string. No system states the duty contract in machine-checkable form (inputs, whether it may mutate, output kind, exit semantics) except treefmt for formatting.
5. **Repository-owned pins vs catalogue defaults.** Catalogues (Trunk, qlty, MegaLinter) ship "known good" versions that drift; image-based systems (MegaLinter, Super-Linter) cannot pin tools independently.
6. **Non-diagnostic duties** (licence checks, dependency audit, secret scanning) are squeezed into "linter"; their natural outputs (inventory, advisory list) are not first-class, although SARIF can carry them as results.

#### 2.5 Implications for Codebase (deduction, not fact)

- Separate four nouns: **duty** (what the contract requires: `format`, `lint`, `typecheck`, `test`, `secrets`, `licences`, `audit`), **tool** (pinned program + install source + checksum), **adapter** (data: how a tool fulfils a duty, per mode `check`/`fix`, output kind, parser), **policy** (blocking, baseline, changed-only, severity remap).
- Use data for adapters, with version-ranged variants (Trunk) and rich metadata (MegaLinter: licence, rules URL, config arg, fix arg).
- Normalise to an LSP/RDFormat-shaped diagnostic in memory, persist and exchange SARIF 2.1.0; keep `rewrite` and `pass/fail` as distinct output kinds.
- Give each duty a behavioural contract (treefmt style) that adapters are tested against.
- Treat portable config and rule equivalence as an explicit, optional mapping layer; nobody has solved it, so it should not block the core model.

## Sources

Each finding names its source inline, with its URL; all were read on 2026-12-07 from the official docs or the tool's own repository. Claims marked unverified could not be checked on a primary page.
