+++
id = ""
type = "DBT"
title = "The task fmt of the layer rust still reads rustfmt.toml while the engine of format reads the rendered config"
status = "triage"
priority = "medium"
source = "MIS-0100"
closed_by = ""
+++

## What

A repository on the layer `rust` has two ways to check formatting: the task `fmt` (`cargo fmt --check -p <package>`, inputs `/rustfmt.toml` and `/.rustfmt.toml`, reads the file of the tree) and the engine `rustfmt` of `format` (reads the config rendered from `[capabilities.format]`). With settings in the contract and no file, `fmt` uses the rustfmt defaults and `format` the settings, so the two can disagree. The mission left `fmt` alone (the layer's `check` workflow still runs it); replacing it is part of `codebase fix` and the move of the layer's requirements (MIS-0102 and the later DLV-0015 mission).

## Where

`layers/rust/files/codebase.toml.j2` (`[tasks.fmt]`), `layers/rust/engines/rustfmt.toml`, `layers/rust/CHANGELOG.md` 1.5.0.
