+++
id = ""
title = "Swapping the engine of format changes the line width silently when the contract sets none"
type = "RSK"
status = "triage"
priority = ""
source = "MIS-0101 review"
closed_by = ""
+++

## What

The renderers write nothing for a setting the contract leaves out, so each engine falls back to its own default. oxfmt's default `printWidth` is 100 and Prettier's is 80 (registry/tools/README.md, from the vendors' docs). A repository that sets no `line_width` changes width when it swaps oxfmt for Prettier, with no warning.

## Where

`crates/codebase-contract/src/render.rs`, `layers/ts/engines/`. Options: the layer sets a default for each DEC-0085 §1 setting, or the swap prints the settings it leaves to the engine.
