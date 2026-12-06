+++
id = "TSK-0128"
title = "MIS-0098 leftovers: the reports of diagnostics, one stream per parser, a fragment per engine"
status = "triage"
priority = ""
source = "NB-0128 (archive/notebook/NB-0128-mis-0098-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0098/report.md`.

Settled by MIS-0098: NB-0123 N1 (a SARIF result with no file is read at `fallback_path`, which the runner sets to `codebase.toml`), NB-0124 N3 (the pattern of a `regex` adapter is compiled when the task is made, CBK-0662) and NB-0124 N8 (the `tool` of an engine must be an entry of the toolchain, CBK-0660; nothing is installed or run to check it).

What is left:

- **N1.** The diagnostics of an engine task are printed (text) and written in the run JSON only. The Markdown report (`--report-md`), the GitHub annotations and check runs (`--annotate github`, `--checks github`) and a SARIF output of `codebase run` do not carry them yet. Each needs the diagnostic mapped to the form of its target (annotations are capped, a check run has a title and a summary, SARIF wants the rules listed once); a follow-up mission, with the limits of `research/github-reporting-limits.md`.
- **N2.** The parser reads one stream: the standard output, or the standard error when the standard output is empty. The mission said "standard output and error"; reading both would make a note of `rustup` on standard error (a component that is installed, a channel that is synced) a parse error for `unified-diff`, and clippy prints JSON on one stream and its summary on the other. An adapter that needs the other stream, or both, needs a key in the table (`parse_stream`), which is a change of the engine schema.
- **N3.** The pin printed in a diagnostic (`engine_version`) is the pin of the toolchain entry (the channel `1.93.0`), not the version of the tool (rustfmt is `1.8.0`). Reading the real version means running the tool (`engine_version`, out of scope here); `certified` of the engine file says the range the output was checked against.
- **N4.** A layer sets the engine of `format` in `layers/rust/rules/rust-toolchain-file/rule.toml`, a rule directory whose fragment also carries a `[capabilities.format]` table (NB-0124 N1 said this reads oddly). The reason it is that file is that a directory under `rules/` needs a rule of the same name with fixtures. A `contract.toml` at the root of a layer is the clean place and a decision of its own.
- **N5.** `codebase.toml` of an engine task is the place CBK-0661 points at when the engine file is unknown, and the SARIF fallback names `codebase.toml` even for a layer that has none at the root: the same file for every repository, which is right for a repository-level finding, and wrong for a tool that reports on a file it names badly.
- **N6.** The task `fmt` of the rust layer and the workflow `check` still exist beside `format`: a repository that requires `format` runs rustfmt twice in `codebase run check` and `codebase run format`. MIS-0102 replaces the task when `codebase fix` exists.
- **N7.** Adding the minor version of `base` moved the `shop-v2` change set of the update tests one more time (to 1.7.0), and the three tests that name the tree's version (`base_layer_update.rs`) with it. NB-0125 said the same: a test that names the version of the tree is a tax on every release of a layer. A constant read from `layers/base/layer.toml` would end it.
