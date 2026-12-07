+++
id = "DEC-0085"
title = "Portability is measured in five levels; rules are named in the vocabulary of the tool a family replaces, and a switch reports what it keeps and loses before it acts"
status = "accepted"
kind = "product"
gain = "Changing the tool of a duty becomes a one-line change with a known cost, shown before anything is touched; no system surveyed offers it."
risk = "Rule maps are work to build and keep current per adapter; a rule marked exact can still behave differently in an edge case."
size = "L"
size_means = "The rule-map format, coverage reporting and `duty switch --dry-run`, then one rule map per adapter, built adapter by adapter."
review_if = "A switch announced as exact produces a measurable change in findings on a real repository, or upstream tools publish their own cross-tool rule identifiers."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

`design/19` §6 calls normalised rule identifiers "a convenience, never a promise". The owner's goal (2026-12-07) is portability: replace one tool with another cheaply, carrying the configuration and, where possible, the rules. RES-0002 found that no aggregator (Trunk, qlty, MegaLinter, treefmt, dprint, golangci-lint) translates rules between tools: rule translation exists only in the migration commands of tools that replace an incumbent (`biome migrate eslint`, `@oxlint/migrate`, `oxfmt --migrate=prettier`, Ruff's reuse of flake8 codes). Those tools all align on the incumbent's vocabulary: Oxlint keeps ESLint rule names, Ruff keeps flake8 codes under prefixes, each Biome rule page names its source ("Same as no-debugger"). SARIF 2.1.0 has the fields to carry equivalences (`taxonomies`, `relationships`) but no tool publishes them. Security rules already share CWE.

DEC-0072 (settings rendered at run time, a native escape hatch) stays; this decision adds the levels above it.

## Decision

1. **Five levels of portability**, reported per duty:
   - L0 *run*: the duty's contract (DEC-0082) is met by every certified adapter;
   - L1 *report*: the result form of the family (DEC-0084);
   - L2 *settings*: a small neutral set per duty (line width, indent, quotes, line endings for `format`; a level for `lint`), rendered by each adapter (DEC-0072);
   - L3 *rules*: see 2;
   - L4 *suppressions and baselines*: DEC-0086.
2. **Rules are named `<vocabulary>:<id>`**, where the vocabulary is the de facto one of the family's incumbent: `eslint:` for JavaScript and TypeScript, `ruff:` (flake8 codes and their prefixes) for Python, `clippy:` for Rust, `cwe:` for security. Codebase invents no rule names. Each adapter carries a rule map: for each rule of the vocabulary it supports, its own id and a match of `exact`, `approx` or `missing`, plus the options it translates.
3. **The contract states rules in that vocabulary** (`rules = { "eslint:no-unused-vars" = "error" }`); rules with no mapping go in `native`, which is reported as not portable.
4. **`codebase duty switch <duty> <tool> --dry-run`** prints, before any change: settings translated, rules exact / approximate / missing (by name), native settings that will be lost, suppressions the new tool will not read (DEC-0086), and the result form (unchanged). Without `--dry-run` it changes the contract line, runs the new tool in fix mode as one commit on a clean tree, and adds that commit to `.git-blame-ignore-revs`.

## Options set aside

- **A neutral rule vocabulary of Codebase's own**: a third vocabulary nobody else uses, while the tools already converge on the incumbent's.
- **Leave rules native (the aggregators' choice)**: then a switch rewrites the configuration by hand, the pain the owner wants gone.
- **Trust the published compatibility rates** (Biome "97 %" of Prettier output, oxfmt "about 99 %" of files): undated and without scope (RES-0002); measured on our own code instead, by a bench.

## Consequences

Each adapter of the code and architecture families ships a rule map with its fixtures. The fleet view can show how portable each repository's configuration is (share of native settings). Building the first maps (oxlint and Biome against `eslint:`) is the measure of the cost; a bench on stackforge's configuration comes first.

## Delta

- `+ FEAT-0001` `codebase duty switch <duty> <tool> [--dry-run]`: reports settings, rules and suppressions kept, approximated and lost, then switches in one commit. Status: proposed.
- `+ CNV-0003` Rules are named `<vocabulary>:<id>` in the vocabulary of the family's incumbent (eslint, ruff, clippy, cwe); Codebase invents no rule names.
