+++
id = "DLV-0020"
title = "Portable rules and suppressions: `codebase duty switch` says what is kept and moves the rest"
status = "planned"
goal = "On a TypeScript repository, `codebase duty switch lint <tool> --dry-run` lists the settings, rules and suppressions kept, approximated and lost, and the switch itself rewrites them in one commit."
origin = "human"
initiative = ""
plan = "DEC-0085"
appetite = "3 weeks"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

Also planned by DEC-0086 (portable suppressions). Builds on DLV-0018. It extends `codebase engine switch` of DLV-0015 (MIS-0102), which reformats only, to rules and suppressions under the new name.

## Exit criteria

- [ ] The portability level (L0 to L4) of each duty and adapter is reported by `codebase duties` (DEC-0085 §1).
- [ ] The neutral settings of `format` and `lint` (L2) render to each certified adapter's config.
- [ ] The contract states rules as `eslint:<id>` for TypeScript; the oxlint adapter and one other `lint` adapter carry a rule map (`exact`, `approx`, `missing`); unmapped rules go in `native`, reported as not portable (DEC-0085 §2, §3).
- [ ] `codebase duty switch lint <tool> --dry-run` prints settings translated, rules by match, native settings lost and suppressions the new tool will not read; without `--dry-run` it changes the contract, runs the fix in one commit on a clean tree and adds it to `.git-blame-ignore-revs` (DEC-0085 §4).
- [ ] Lasting waivers in the contract carry a Codebase fingerprint, reason, owner and expiry, and filter results whichever tool produced them (DEC-0086 §2).
- [ ] On switch, inline comments the new tool will not read are rewritten through the rule map; a `missing` rule's comment becomes a lasting waiver reported for review (DEC-0086 §3).
- [ ] Shown on a copy of stackforge: the dry run's counts are recorded in the mission's report.

## Risks

The choice of the second `lint` adapter needs measuring (rule coverage of the `eslint:` vocabulary on stackforge): a bench (`nf-bench`) first. Rule maps written by agents may claim `exact` where behaviour differs: each `exact` entry needs a fixture.

## Out of scope

Rule maps for Python and Rust (`ruff:`, `clippy:`), the `cwe:` vocabulary, baselines imported from a tool's own format.
