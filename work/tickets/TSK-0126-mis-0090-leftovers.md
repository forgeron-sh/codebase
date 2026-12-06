+++
id = "TSK-0126"
title = "MIS-0090 leftovers: the double contract load, two decisions of the coder, what the hooks do not do yet"
status = "triage"
priority = ""
source = "NB-0126 (archive/notebook/NB-0126-mis-0090-leftovers.md)"
closed_by = ""
+++

From the coder of MIS-0090 (`work/runs/MIS-0090/report.md`).

- **N1.** `codebase hook run` loads the contract to read the steps and the command it runs (`check`, `commit-msg`) loads it again. About 10 ms of the 56 ms measured in this repository (S1, `docs/hooks.md`); nothing in a repository without layers. Hand the loaded contract down when MIS-0094 reshapes the steps.
- **N2.** Decision of the coder where the contract left room: `codebase:commit-msg` in `pre-commit` is CBK-0116 like any entry that is no step (the message does not exist before the commit), while `codebase:check` is accepted in both events. An empty list is the same as an absent event (the default step). Owner may want the other reading.
- **N3.** `pre-push` stays a `Vec<String>` of unvalidated entries (owner decision of 2026-12-05). The fixtures `forgeron.toml` and `all-sections.toml` keep their old-form `pre-push` lines until MIS-0095.
- **N4.** Husky is recognised by `core.hooksPath` ending in `.husky/_`, or by the word `husky` anywhere in the hook text: a hand-made hook that mentions husky is named husky in the refusal. Harmless (the hook is refused all the same), but the name can be wrong.
- **N5.** The dispatcher does not read standard input and does not hand it to the chained hook: fine for `commit-msg` and `pre-commit`, to be done with the stdin of `pre-push` (MIS-0095, `design/17` section 5).
- **N6.** The hooks are not executed on Windows by any test (the contract asks for placement and text only). Running a commit through the dispatcher with the `sh` of Git for Windows is a post-merge check for the thread.
- **N7.** `hooks status` needs a valid contract (it reads `on_missing`), `uninstall` does not. A repository whose contract is broken can be uninstalled but not inspected.
- **N8.** `design/17` section 4 still shows the table form (`[hooks.pre-commit] steps = [...]`) that MIS-0094 builds; a note under it says what MIS-0090 shipped.

From the review (`work/runs/MIS-0090/review.md`), none blocking.

- **N9.** `crates/codebase/src/hooks.rs` dispatcher text: `[ -f "$previous" ]` runs a chained hook that git itself would ignore because it is not executable. After `install --mode chain` over such a hook every commit fails with "Permission denied". Use `[ -x ]` or refuse or warn at install, with a test.
- **N10.** A dispatcher of a newer format (v2) is treated as ours and rewritten as v1.
- **N11.** A shared `core.hooksPath` is written without a warning.
- **N12.** The docs commit of the mission also carries three small clippy-style edits to `hooks.rs`.
