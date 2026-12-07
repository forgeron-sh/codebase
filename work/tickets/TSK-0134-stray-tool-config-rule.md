+++
id = "TSK-0134"
title = "A check rule that reports a tool config file the rendered config makes the tool ignore"
status = "backlog"
priority = "medium"
source = "MIS-0100"
closed_by = ""
+++

## What

With a renderer, `rustfmt` reads the rendered config and ignores a `rustfmt.toml` or `.rustfmt.toml` of the tree. `codebase explain engine <capability>` lists such a file as `ignored`, but nothing in `codebase check` says so: a repository that keeps its old `rustfmt.toml` after adopting the layer `rust` 1.5.0 changes nothing visibly and the file silently stops mattering. A rule (a warning that becomes an error later, like the others) could name the file and say to move its settings into `[capabilities.format]` or `native_file`.

## Where

`crates/codebase/src/explain_engine.rs` (`ignored`), `crates/codebase-contract/src/render.rs` (`tool_files`), `docs/capabilities.md`.

## Triage

Sorted on 2026-12-07 by `nf-plan`: backlog, priority raised to medium after the review of MIS-0100. A repository on rust 1.5.0 that keeps a `rustfmt.toml` and sets no `[capabilities.format]` settings now has its file ignored by rustfmt, with no warning at `codebase run`.
