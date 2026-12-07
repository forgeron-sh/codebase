+++
id = "RES-0002"
title = "What is really portable between linters, formatters and scanners"
status = "current"
kind = "survey"
checked = "2026-12-07"
feeds = ["DEC-0085", "DEC-0086", "DEC-0084"]
+++

## Question

When a duty changes tool, what can carry over: settings, rules, suppressions, output? With which evidence?

## Findings


All sources accessed 2026-12-07. "Page date" is the date the page itself shows; most official tool docs carry no date, so their claims are marked *undated*. Claims I could not confirm from a primary source are marked **[unverified]**. Counts I made by hand from a page are marked **[hand count]**.

### 1. Lint rule portability

#### Biome
- `biome migrate eslint` reads legacy and flat ESLint configs, follows `extends`, loads shared and plugin configs, migrates globals, overrides and `.eslintignore`. By default only rules that are **identical** to the ESLint rule are migrated; `--include-inspired` adds the "inspired" ones, and even then "the result does not behave exactly like ESLint" (some options are not implemented, some rules differ on purpose). Plugin rules with no Biome equivalent must be configured "by hand". The migration sets the preset to `none`, so "only the rules enabled explicitly run". Source: https://biomejs.dev/guides/migrate-eslint-prettier/ (*undated*, schema 2.6.10).
- `biome migrate prettier` writes **every** option explicitly "to keep your current output" because Biome's defaults differ (tabs vs spaces). Also `biome migrate stylelint` (JSON/JS configs only, not YAML).
- Rule source metadata: each rule page states its origin, e.g. `noDebugger` says "Same as no-debugger" for ESLint and Deno lint; diagnostic category `lint/suspicious/noDebugger`; "This rule has an unsafe fix". Source: https://biomejs.dev/linter/rules/no-debugger/. The rules index has a "Rule sources" section listing ~60 upstream tools (ESLint, typescript-eslint, Clippy, Deno Lint, Oxlint, Stylelint, markdownlint, ~36 `eslint-plugin-*`) plus "Biome exclusive rules". Source: https://biomejs.dev/linter/rules-sources/ **[hand count, approximate]**. This "same / inspired" tag per rule is the closest thing to a published cross-tool mapping table that I found.
- No Biome page I read says Biome honours or converts `eslint-disable` comments. **[unverified: presumed not]**

#### Oxlint
- `@oxlint/migrate` converts ESLint v9/v10 flat configs into `.oxlintrc.json`: severities and options, per-path overrides, globals → `env`/`globals`, ignore patterns. ESLint v8 `.eslintrc.*` must first go through `@eslint/migrate-config`. JS plugins are migrated by default (`--js-plugins=false` to disable); the JS plugin API covers "a vast majority of the ESLint v9 API" but not all plugins. "Some rules may not yet be available." Source: https://oxc.rs/docs/guide/usage/linter/migrate-from-eslint (*undated*).
- Rule names follow ESLint names with a plugin prefix (e.g. `typescript/no-floating-promises`). The claim "same names as ESLint" came only from a third-party aggregator **[unverified as a general rule]**.
- Rule counts conflict across Oxc pages: "800+" (migration page), "885+" (linter page) and "650+" (blog 2026-03-11). No dated, scoped figure: do not cite one.
- Coexistence path: `eslint-plugin-oxlint` is an ESLint config that turns off the rules Oxlint already covers, so both run side by side (`oxlint && eslint`).

#### Ruff
- Rule codes reuse the upstream tool's codes behind a prefix that names the source: `F` Pyflakes, `E`/`W` pycodestyle, `C90` mccabe, `I` isort, `N` pep8-naming, `UP` pyupgrade, `B` flake8-bugbear, `PL` Pylint, `S` flake8-bandit, `RUF` Ruff-specific; 59 originating linters listed in the rules filter. Selectors accept a full code or any prefix (`select = ["E", "F", "B"]`). Sources: https://docs.astral.sh/ruff/linter/ , https://docs.astral.sh/ruff/rules/ (*undated*).
- For flake8 core plugins, the code is kept verbatim (E501 stays E501), so existing `# noqa: E501` comments keep working. For Pylint and Bandit the code is re-prefixed (e.g. Pylint `R0913` → `PLR0913`, Bandit `B101` → `S101`) **[unverified mapping examples; pattern visible in the prefix list]**, so their old suppressions do not carry over as-is.
- Coverage claims (Ruff FAQ, *undated*, "at time of writing"): Pylint "~409 total rules", Ruff "over 900", "at least 209 overlap". Ruff "does not support custom lint rules", which is its main gap versus Flake8. https://docs.astral.sh/ruff/faq/
- `lint.external`: codes "unsupported by Ruff, but should be preserved when (e.g.) validating `# noqa` directives" (example `external = ["V"]` for vulture). This is the one explicit mechanism I found for coexisting with another tool's suppression codes. https://docs.astral.sh/ruff/settings/

#### golangci-lint
- An aggregator: it bundles linters under one config (`linters.settings.<name>`) and one runner; formatters are a separate section. The linters page (page date 2026-12-06) lists about 115 linters, 3 deprecated **[hand count by the fetch tool]**. https://golangci-lint.run/docs/linters/
- It does not translate rules between linters. It unifies **enablement, exclusions, suppression syntax and output**: one `//nolint:<linter>[,<linter>]` directive for every bundled linter, `linters.exclusions.rules` (by path, linter, text, source), presets. https://golangci-lint.run/docs/linters/false-positives/ (page date 2026-12-06).

#### Semgrep
- Rules are YAML with a free `id`; the registry requires `technology`, `category` and `references` for every rule, and for `category: security` also `cwe`, `owasp`, `confidence`, `likelihood`, `impact`, `subcategory`, `vulnerability_class`. https://docs.semgrep.dev/contributing/contributing-to-semgrep-rules-repository (*undated*). Semgrep is the clearest case of a tool attaching **cross-tool taxonomies** (CWE, OWASP) to each rule.

#### ESLint flat config
- Rule IDs are `<namespace>/<rule>`, and the namespace is the key the user picks in `plugins`: "you don't need to use the same name that the plugin prescribes" (example `jsd/require-description`). https://eslint.org/docs/latest/use/configure/plugins. So even inside ESLint a rule ID is **config-local**, not globally stable. A portability layer must normalise it (e.g. to the npm package name).

#### Shared cross-tool identifiers
- **No general shared rule-ID scheme exists.** What exists:
  - De facto: ESLint rule names as the lingua franca of JS linters (Biome "same as", Oxlint names, `eslint-plugin-oxlint`); flake8 codes for Python (Ruff).
  - CWE for security weaknesses (Semgrep metadata; SARIF taxonomies). CWE page (updated 2026-10-22) shows both "CWE Version 4.21 Now Available" and CWE 5.0 / Schema 8.0 "with breaking changes" due 2026-10-28; which is current could not be settled from the page. https://cwe.mitre.org/
  - SARIF 2.1.0 (OASIS, 2020-03-27; errata01 2023-08-28) has the machinery but not the vocabulary: `ruleId` ("stable value which an analysis tool associates with a rule"), `taxonomies`/`taxa` (CWE given as the example), `reportingDescriptorRelationship` with kinds such as `superset`, `equals`, `incomparable`. A tool could publish "my rule X equals ESLint rule Y" as a relationship; I found no tool that does. https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/sarif-v2.1.0-errata01-os-complete.html

### 2. Suppression comments

| Tool | Inline syntax | Honours another tool's comments? | Unused-suppression check |
|---|---|---|---|
| ESLint | `eslint-disable`, `-line`, `-next-line`, `eslint-enable` | n/a | yes (`reportUnusedDisableDirectives`) **[from memory]** |
| Oxlint | `oxlint-disable`, `-enable`, `-line`, `-next-line` | **Yes**: "the same keywords are supported with `oxlint` replaced by `eslint`", "useful during migration". Comments only toggle rules, never options. https://oxc.rs/docs/guide/usage/linter/ignore-comments | `--report-unused-disable-directives`, off by default |
| Biome | `// biome-ignore <category>: <reason>`, `biome-ignore-all` (top of file), `biome-ignore-start`/`-end`; reason **required**; targets `lint`, group, rule, `format`, `syntax`, plugin | Not documented **[presumed no]** | Yes, reported. `biome lint --suppress --reason=...` bulk-inserts suppressions. https://biomejs.dev/analyzer/suppressions/ |
| Ruff | `# noqa: CODE`, file `# ruff: noqa[: CODE]`, block `# ruff: disable[...]`/`enable[...]` | **Yes**: "Ruff will also respect Flake8's `# flake8: noqa` directive"; codes are flake8's own; `lint.external` keeps foreign codes | `RUF100`; `--add-noqa` bulk insert |
| Rust (rustc/clippy) | `#[allow(..)]`, `#[expect(..)]` attributes; levels also in `[lints.rust]`/`[lints.clippy]` of Cargo.toml (Rust 1.74+) https://doc.rust-lang.org/cargo/reference/manifest.html | language-level, shared by rustc, clippy, rustdoc | `#[expect]` warns when unfulfilled **[from memory]** |
| golangci-lint | `//nolint:<linter>[,..] // reason`; strict syntax (no spaces) | one syntax for all bundled linters | via `nolintlint` linter **[not on the page read]** |
| Semgrep | `nosemgrep[: rule-id]`; ignored findings are still reported as "Ignored"; `nosem` deprecated https://docs.semgrep.dev/ignoring-files-folders-code | not documented | n/a |
| Gitleaks | `gitleaks:allow` on the line; `.gitleaksignore` of fingerprints (commit:path:rule:line, "experimental") https://github.com/gitleaks/gitleaks | n/a | n/a |
| Trunk (meta) | `trunk-ignore(<linter>/<rule>)`, `-begin`/`-end`, `-all`; `trunk-ignore(trunk)` for unused https://docs.trunk.io/code-quality/linters/ignoring-issues-and-files | it is a layer above; whether it rewrites into native comments is not documented **[unverified; presumably it filters results]** | yes |
| qlty (meta) | `qlty-ignore: <tool>[:rule]`, region prefixes `+`/`-`, `>`; justification in parentheses https://docs.qlty.sh/cli/silencing-issues.md | native suppressions not documented | n/a |
| Prettier/oxfmt | `prettier-ignore`; oxfmt accepts `// prettier-ignore`, `// oxfmt-ignore` only JS/TS | oxfmt honours Prettier's | n/a |

Finding: the tools that win migrations accept the incumbent's comment (Oxlint ← ESLint, Ruff ← flake8, oxfmt ← Prettier). Meta-runners (Trunk, qlty) add **their own** tool-qualified syntax (`<tool>/<rule>`) instead. SARIF models the outcome (`suppression.kind` = `inSource` | `external`, `status` = `accepted`/`underReview`/`rejected`, `justification`, §3.35), not the syntax.

Note: Gitleaks README now says it is "feature complete", future releases "security patches only", author focusing on Betterleaks. Relevant when choosing a default secrets engine.

### 3. Format config portability

- **EditorConfig** readers:
  - Prettier: reads `.editorconfig` (`end_of_line`, `indent_style`, `indent_size`, `max_line_length`), overridden by `.prettierrc`; search stops at project root. https://prettier.io/docs/configuration
  - Biome: `formatter.useEditorconfig`, **default false**; reads `indent_style`, `indent_size`, `end_of_line`, `insert_final_newline`; one file only, no nested cascade, no `root`; `biome.json` wins. https://biomejs.dev/reference/configuration/
  - oxfmt: reads `end_of_line`→`endOfLine`, `indent_style`→`useTabs`, `indent_size`→`tabWidth`, `max_line_length`→`printWidth`, `insert_final_newline`; nearest file only, not merged. https://oxc.rs/docs/guide/usage/formatter/config
  - dprint: config page does not mention EditorConfig **[unverified: presumed no]**. dprint has its own four global keys (`lineWidth`, `indentWidth`, `useTabs`, `newLineKind`) passed to plugins, overridable per plugin, with no enforced defaults. https://dprint.dev/config/
  - rustfmt: no EditorConfig support found; a third-party `cargo-efmt` (Codeberg, commit 2026-07-22) exists precisely because rustfmt does not. **[unverified: no official issue located]**
  - So EditorConfig carries only ~4-5 layout properties (indent style/size, EOL, final newline, line length) and readers differ on cascade.
- **Prettier compatibility claims**:
  - Biome: "matches Prettier's output in 97% of cases" — https://biomejs.dev/formatter/differences-with-prettier/ , *undated*, scope not stated; differences listed as intentional.
  - oxfmt: "about 99% of files match Prettier's output exactly" on its conformance suite of real code; 200+ documented intentional divergences; "uses Prettier's output as its baseline, but does not reproduce its bugs" — https://oxc.rs/docs/guide/usage/formatter/migrate-from-prettier , *undated*. Default `printWidth` 100 vs Prettier 80 (migration sets 80 if absent). `oxfmt --migrate=prettier` reads JSON `.prettierrc`, `package.json#prettier`, JS/TS configs (evaluated statically); not YAML/JSON5/TOML; four popular plugins mapped to built-ins, others skipped with warning.
  - Ruff formatter vs Black: "> 99.9% of lines are formatted identically" on Black-formatted Django and Zulip — Ruff FAQ, *undated*.
  - None of these percentages has a date; quote them with the source and "undated".
- **dprint plugins**: Wasm plugins (sandboxed) and process plugins (not sandboxed); wrappers exist for Prettier, Biome, Oxc, Ruff, shfmt, clang-format, etc., plus `exec` for any CLI. https://dprint.dev/plugins/

### 4. Output standards

| Domain | Standard | Native emitters seen (primary docs) |
|---|---|---|
| Lint/SAST | **SARIF 2.1.0** (OASIS) | Biome (`--reporter=sarif`), Oxlint (`-f sarif`), Ruff (`--output-format sarif`), golangci-lint, Semgrep **[--sarif from memory]**, Gitleaks, osv-scanner. **Not native**: ESLint (built-ins are `stylish`, `json`, `json-with-metadata`, `html`; SARIF via third-party formatter), Clippy (via `clippy-sarif` from psastras/sarif-rs, which also wraps shellcheck, hadolint, clang-tidy, miri) |
| Lint | **reviewdog rdjson/rdjsonl** (RDFormat, "Proposed / Experimental", 2020-06-15; modelled on LSP Diagnostic but multi-file, with inline `suggestions` = fixes, `code.value`/`code.url` for rule id) | Biome, Ruff. reviewdog consumes errorformat, rdjson, rdjsonl, diff, checkstyle, SARIF 2.1.0 |
| Lint | Checkstyle XML | Biome, Oxlint, golangci-lint |
| Lint | LSP Diagnostic | editor-side; 0-based UTF-16 positions, fixes split into code actions (per RDFormat critique) |
| Lint | GitLab Code Quality / GitHub annotations | Biome, Oxlint, Ruff (`gitlab`, `github`) |
| Tests | **JUnit XML** (de facto, no formal spec **[from memory]**) | also emitted by linters: Biome, Oxlint, Ruff, golangci-lint, Gitleaks |
| Tests | **TAP 14** (testanything.org, 2022; plan, ok/not ok, SKIP/TODO, YAML diagnostics, subtests) | |
| Tests | **CTRF** (community, MIT; example shows `specVersion 0.3.0`; reporters for Jest, Vitest, Playwright, Pytest, Go…; native vs plugin not stated) https://ctrf.io/ | |
| Coverage | lcov, Cobertura XML | **[not researched in primary sources this round]** |
| SBOM | **CycloneDX** 1.7 (2025-10-21), ECMA-424 (2025-12-10), covers licences and vulnerabilities/VEX; **SPDX** 3.0 current, 2.3 previous, ISO/IEC 5962:2021 | Syft emits Syft JSON, SPDX JSON/tag-value, CycloneDX JSON/XML; `syft convert` is experimental: "Converting between non-Syft formats loses data", "Avoid chaining conversions", keep Syft JSON as source (page 2026-11-20) https://oss.anchore.com/docs/guides/sbom/conversion/ ; osv-scanner emits SPDX 2.3 and CycloneDX 1.4-1.7 |
| Vulns | **OSV schema** (OpenSSF; example shows 1.7.4); used by GitHub Advisories, PyPA, RustSec | osv-scanner (table, markdown, vertical, html, json, sarif, spdx, cyclonedx) |

### 5. "One config, many tools" projects

| Project | What is unified | What stays native | Portability depth |
|---|---|---|---|
| **treefmt** ("the formatter multiplexer") | file → formatter routing, one run, caching | each formatter's own config | Orchestration only. Its formatter spec is a useful contract: CLI `<command> [options] [...<files>]`, MUST process given files and write back in place, SHOULD be idempotent, MUST exit non-zero on error, path-independent or implement stdin spec. https://github.com/numtide/treefmt (docs/site/reference/formatter-spec.md) |
| **dprint** | 4 global layout keys, one config file, plugin download | plugin-specific keys | The only one that actually propagates shared settings into engines |
| **golangci-lint** | enablement, settings blocks, `//nolint`, exclusions, outputs | each linter's semantics | Single-ecosystem aggregator |
| **Trunk Code Quality** | tool install/version pinning, hold-the-line (only new issues, line-level), `trunk-ignore`, output parsing | native config files **[how trunk.yaml coexists not documented on pages read]** | Results-level unification |
| **qlty** (Fair Source, BSL 1.1 → open source via DOSP) | plugin enablement, `[[triage]]` to override level/category of issues, `qlty-ignore`, "new issues only" | native configs referenced via `config_files` | Results-level; "60+ linter plugins" vs "70+ tools" — inconsistent on its own README |
| **MegaLinter** | one Docker image, enablement, reporters incl. SARIF | native configs, looked up in workspace then `LINTER_RULES_PATH` (default `.github/linters`), else a MegaLinter default template (e.g. `PYTHON_RUFF_CONFIG_FILE` default `.ruff.toml`) | Orchestration + aggregated reports |

None of them translates rule configuration between engines. Translation exists only **inside migration commands of the challenger** (Biome, Oxlint, oxfmt, Ruff's flake8 compatibility).

### 6. Conclusions

#### What is portable
- **Fully**: the *invocation contract* (files in, exit code, in-place write — treefmt spec); *result formats* (SARIF, JUnit, CycloneDX/SPDX, OSV, lcov/Cobertura) — every modern engine emits at least one, and converters fill gaps (clippy-sarif); *file scoping* (include/ignore globs); *enable/disable of a duty*; *basic layout* (indent style/size, EOL, final newline, line width) via EditorConfig or dprint-style keys.
- **Partially**: *rule selection* within one language family where a de facto naming exists (ESLint names for JS/TS; flake8 codes for Python), always lossy (Biome "same" vs "inspired", Oxlint "some rules not yet available", Ruff no custom rules); *formatter output* (Prettier-compatible claims 97–99%, Black >99.9%, all undated); *suppressions* when the newcomer honours the incumbent's comments; *severity* (SARIF levels, but each tool maps differently); *security classification* via CWE.
- **Not at all**: rule *options* and semantics across families; custom rules and plugins (except Oxlint's JS plugin API for ESLint plugins); autofix behaviour (safe/unsafe classes differ: Biome "unsafe fix", Ruff `extend-safe-fixes`/`unfixable`); suppressions between unrelated tools (no tool honours `biome-ignore` or `nolint` outside its own world); SBOM round-trips between non-native formats (Syft: data loss).

#### Recommended portability levels (proposal)
- **L0 Run**: the engine meets an invocation contract (args, exit codes, idempotence) — always required.
- **L1 Report**: the engine's results are normalised to one schema per duty (SARIF for diagnostics, JUnit/CTRF for tests, lcov/Cobertura for coverage, CycloneDX or SPDX for SBOM, OSV for vulns). Swapping engines keeps CI, dashboards, baselines.
- **L2 Layout/settings**: a small neutral set of settings rendered into each engine's native config (EditorConfig + dprint-like keys; for linters: duty-level knobs like "strictness", target language version).
- **L3 Rules**: a rule set expressed against a canonical vocabulary (ESLint IDs normalised to package names; flake8/Ruff codes; CWE for security) and rendered per engine with a coverage report (exact / approximate / missing), reusing the engines' own migrators where they exist.
- **L4 Suppressions and baselines**: either (a) keep suppressions out of source, in an external store keyed by SARIF `partialFingerprints` (SARIF `kind: external`), or (b) one neutral inline syntax filtered on results (Trunk/qlty model), with a migration tool for native comments.
- Each engine declares, per duty, which level it reaches; switching costs are then predictable.

#### Hard problems
1. **Suppressions**: native comments are engine-specific, code-addressed by engine-specific IDs, and some tools require reasons (Biome) or strict syntax (nolint). A neutral syntax works only if results are filtered after the run, which loses the engine's own "unused suppression" check unless reimplemented.
2. **Rule semantics drift**: "same name" ≠ same behaviour (Biome says even inspired rules "do not behave exactly"); options often unsupported; counts drift per release and pages disagree (Oxlint 650/800/885).
3. **Identity instability**: ESLint namespaces are user-chosen; Ruff re-prefixes Pylint/Bandit codes; SARIF `ruleId` is tool-local. A canonical ID table must be maintained by the manager.
4. **Autofix differences**: safe/unsafe classifications differ, fixes may conflict between a formatter and a linter, and fix output is not part of most report formats (SARIF `fixes` and rdjson `suggestions` exist but are unevenly emitted **[unverified per tool]**).
5. **Fingerprints for baselines**: hold-the-line needs stable result identity across engines; SARIF `fingerprints`/`partialFingerprints` are defined but tool-computed, so a baseline does not survive an engine swap unless the manager computes its own.
6. **Undated compatibility claims**: Biome 97%, oxfmt ~99%, Ruff >99.9% have no date or scope; treat them as marketing until measured on the repository (a bench).

### Sources (accessed 2026-12-07)
- Biome: https://biomejs.dev/guides/migrate-eslint-prettier/ , https://biomejs.dev/linter/rules-sources/ , https://biomejs.dev/linter/rules/no-debugger/ , https://biomejs.dev/analyzer/suppressions/ , https://biomejs.dev/formatter/differences-with-prettier/ , https://biomejs.dev/reference/configuration/ , https://biomejs.dev/reference/reporters/
- Oxc: https://oxc.rs/docs/guide/usage/linter/migrate-from-eslint , https://oxc.rs/docs/guide/usage/linter/ignore-comments , https://oxc.rs/docs/guide/usage/linter/cli , https://oxc.rs/docs/guide/usage/formatter , https://oxc.rs/docs/guide/usage/formatter/config , https://oxc.rs/docs/guide/usage/formatter/migrate-from-prettier , https://oxc.rs/compatibility
- Ruff: https://docs.astral.sh/ruff/linter/ , https://docs.astral.sh/ruff/rules/ , https://docs.astral.sh/ruff/faq/ , https://docs.astral.sh/ruff/settings/ , https://docs.astral.sh/ruff/configuration/
- golangci-lint (pages dated 2026-12-06): https://golangci-lint.run/docs/linters/ , https://golangci-lint.run/docs/linters/false-positives/ , https://golangci-lint.run/docs/configuration/cli/
- Semgrep: https://docs.semgrep.dev/ignoring-files-folders-code , https://docs.semgrep.dev/contributing/contributing-to-semgrep-rules-repository
- ESLint: https://eslint.org/docs/latest/use/configure/plugins , https://eslint.org/docs/latest/use/formatters/
- Gitleaks: https://github.com/gitleaks/gitleaks
- Cargo lints: https://doc.rust-lang.org/cargo/reference/manifest.html ; sarif-rs: https://github.com/psastras/sarif-rs
- SARIF 2.1.0 errata01 (2023-08-28): https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/sarif-v2.1.0-errata01-os-complete.html
- reviewdog: https://github.com/reviewdog/reviewdog , https://github.com/reviewdog/reviewdog/tree/master/proto/rdf
- CTRF: https://ctrf.io/ ; TAP 14: https://testanything.org/tap-version-14-specification.html
- CycloneDX: https://cyclonedx.org/specification/overview/ ; SPDX: https://spdx.dev/use/specifications/ ; Syft: https://github.com/anchore/syft , https://oss.anchore.com/docs/guides/sbom/conversion/ ; OSV: https://osv.dev/ , https://google.github.io/osv-scanner/output/ ; CWE: https://cwe.mitre.org/
- Prettier: https://prettier.io/docs/configuration ; dprint: https://dprint.dev/config/ , https://dprint.dev/plugins/ ; rustfmt/EditorConfig: https://codeberg.org/filmroellchen/cargo-efmt
- Meta-runners: https://github.com/numtide/treefmt , https://docs.trunk.io/code-quality/overview , https://docs.trunk.io/code-quality/linters/ignoring-issues-and-files , https://github.com/qltysh/qlty , https://docs.qlty.sh/cli/silencing-issues.md , https://docs.qlty.sh/cli/qlty-toml.md , https://megalinter.io/latest/ , https://megalinter.io/latest/config-variables/ , https://megalinter.io/latest/descriptors/python_ruff/

### Not researched / gaps
- Coverage formats (lcov, Cobertura) and which test runners emit them natively.
- Exact SARIF `fixes` and `deprecatedIds` emission per tool.
- Whether Trunk rewrites `trunk-ignore` into native comments or filters results.
- Biome "same"/"inspired" counts per source (page truncated).

## Sources

Each finding names its source inline, with its URL; all were read on 2026-12-07 from the official docs or the tool's own repository. Claims marked unverified could not be checked on a primary page.
