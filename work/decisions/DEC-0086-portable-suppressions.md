+++
id = "DEC-0086"
title = "Inline suppressions keep the incumbent's syntax where the new tool honours it; lasting waivers live in Codebase with a fingerprint, a reason, an owner and an expiry; a switch rewrites what the new tool cannot read"
status = "accepted"
kind = "product"
gain = "Suppressions survive a change of tool; long-lived exceptions become visible, owned and dated across the fleet instead of scattered in comments."
risk = "Codebase-held waivers depend on fingerprints that must stay stable across edits; rewriting comments touches many files in one commit."
size = "M"
size_means = "The fingerprint, the waiver store in the contract, and the comment rewrite of `duty switch`, for the first two adapters."
review_if = "Waivers get lost or misapplied after ordinary edits, or a tool starts honouring a neutral syntax."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

RES-0002: every tool has its own inline syntax (`eslint-disable`, `biome-ignore`, `oxlint-disable`, `noqa`, `#[allow]`, `//nolint`, `gitleaks:allow`). The tools that win migrations honour the incumbent's comments: Oxlint reads `eslint-disable*`, Ruff reads `# flake8: noqa`, oxfmt reads `prettier-ignore`; Biome's and golangci-lint's are read by no other tool. SARIF models the result of a suppression (`kind`, `status`, `justification`) but not its syntax. A baseline made of a tool's own fingerprints does not survive a change of tool. DEC-0017 already gives waivers an owner and an expiry at the level of the contract.

## Decision

1. **Inline, short-lived suppressions** stay in the code, in the syntax of the family's incumbent (`eslint-disable` for JavaScript and TypeScript, `noqa` for Python, `#[allow]`/`#[expect]` for Rust) whenever the chosen tool honours it. An adapter declares which syntaxes its tool honours.
2. **Lasting waivers** live in the contract, not in comments: a fingerprint computed by Codebase (rule in its vocabulary of DEC-0085, path, a hash of the normalised surrounding lines), a reason, an owner and an expiry (DEC-0017). Codebase filters results against them after the run, whichever tool produced them.
3. **On `duty switch`**, comments the new tool will not read are listed by the dry run and rewritten into its syntax, through the rule map, in the same commit as the switch; a comment whose rule is `missing` in the map becomes a lasting waiver, reported for review.

## Options set aside

- **A neutral inline syntax (`// codebase-ignore lint/...`) filtered by Codebase**: every tool would still compute and report what is then hidden, and editors running the tool directly would show it; a tool's own check for unused suppressions is lost.
- **Leave suppressions native and unmanaged**: a switch silently turns every suppression into a new finding.

## Consequences

`codebase duties --waivers` lists every lasting waiver of the fleet with its owner and expiry. Fingerprint stability needs fixtures (edits above, below and inside the suppressed lines).

## Delta

- `+ CNV-0004` Short-lived suppressions use the incumbent's inline syntax where the tool honours it; lasting waivers live in the contract with a Codebase fingerprint, reason, owner and expiry.
- `+ TRP-0001` A tool's own fingerprints do not survive a change of tool: baselines and waivers use Codebase's fingerprint.
