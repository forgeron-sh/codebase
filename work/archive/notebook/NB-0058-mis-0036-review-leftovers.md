+++
id = "NB-0058"
title = "MIS-0036 review leftovers: an unreachable replay branch, the licence reason in docs/tools.md, install in a doc comment"
status = "fixed"
+++

From the review of MIS-0036 (`work/runs/MIS-0036/review.md`).

- `replay` (`crates/codebase-plan/src/sources.rs`) has an empty-list branch no valid text reaches: `parse` refuses `steps = []`. Harmless; the command line never reaches the fallback search either (only the test helper `merged` of `crates/codebase-plan/tests/workflow.rs` does).
- The new test `the_index_reader_needs_serde_json_without_arbitrary_precision` mostly repeats the `1e400` case of `an_index_entry_keeps_only_the_string_under_its_key`; its cases `7` and numbers under the key do not detect the feature. Its value is its name (NB-0057).
- `docs/tools.md`, Licence: the reason given for refusing a tool whose own licence is GPL, AGPL or LGPL ("no such dependency is accepted in this repository") pulls against the new sentence that the rule of `AGENTS.md` covers dependencies built into Codebase, not tools. Either the manifest check gets its own reason (a choice of the registry) or it goes; for the owner (NB-0057).
- The doc comment of `extends::load` names `setup` but not its alias `install`, which `docs/cli.md` names.
- L4's rule is in `candidate` only; `latest` of a `github-releases` source goes through `version_of` and does not apply it (NB-0057).
