+++
id = ""
title = "A layer can only carry a contract fragment inside a rule directory, which needs fixtures"
type = "TSK"
status = "triage"
priority = ""
source = "MIS-0101"
closed_by = ""
+++

## What

The `ts` layer sets `[capabilities.format] engine = "oxfmt"` as a fragment. A layer merges only `rules/<rule>/rule.toml`, and the self-test (`codebase rules test`, `layers_rules.rs`) wants every such directory to have `expect.toml`, a `pass` and a `fail` fixture with a finding. A fragment that is no rule has no finding, so it sits in `rules/versions-exact/rule.toml`, next to a rule it has nothing to do with. A layer needs a place for such fragments (for instance `fragments/<name>.toml`); the lint and test engines of the next missions will add more.

## Where

`layers/ts/rules/versions-exact/rule.toml`, `crates/codebase/src/extends.rs` (the filter on `rules/`), `crates/codebase/src/rules_test.rs`.

## Triage

To be sorted by `nf-plan`.
