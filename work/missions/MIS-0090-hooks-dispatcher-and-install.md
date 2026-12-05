+++
id = "MIS-0090"
title = "`codebase hooks install` puts one dispatcher in the git hooks directory, coexists with other hook managers, and `commit-msg` and `pre-commit` run Codebase's own checks"
initiative = "INI-0013"
status = "review"
depends_on = []
decided = ["DEC-0067", "DEC-0068", "DEC-0065", "DEC-0039", "DEC-0046"]
touches = ["crates/codebase/src/hooks.rs", "crates/codebase/src/main.rs", "crates/codebase/src/check.rs", "crates/codebase/tests/", "crates/codebase-contract/src/", "crates/codebase-contract/tests/", "crates/codebase-vcs/src/", "tests/fixtures/contract/valid/", "tests/golden/", "schema/codebase-1.json", "docs/hooks.md", "docs/cli.md", "design/17-git-hooks-and-secrets.md", "work/initiatives/INI-0013-git-hooks-and-repository-hygiene.md", "work/notebook/", "work/runs/MIS-0090/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

`codebase hooks install` writes one POSIX `sh` dispatcher for `commit-msg` and `pre-commit` in the repository's git hooks directory. A commit then runs `codebase commit-msg FILE` and `codebase check --staged` through `codebase hook run`, with the same findings and exit codes as running them by hand. Install refuses over a hook it does not own, can chain it, and `uninstall` restores the state before install. The empty-hook cost is measured and recorded.

## Why

DEC-0067 and DEC-0068 (accepted 2026-12-05) make a git hook a workflow with a dispatcher in front. The dispatcher, the install and the coexistence are the part with no dependency on the rest of INI-0013 and the part that writes inside `.git/` (T2). `check --staged` and `commit-msg` exist (MIS-0003) and are what the hooks run first; the table form of `[hooks]` with workflow steps is MIS-0094. Nothing in the repository or the layers reads `[hooks]` today.

## Constraints

- The hooks directory is the output of `git rev-parse --git-path hooks`, run in the repository root, so `core.hooksPath` and linked worktrees are honoured. Git is run through `codebase-vcs` (DEC-0046).
- The dispatcher is a short `sh` script. Its first lines are a marker `# codebase-hook v<N>` and the Codebase version that wrote it. It finds `codebase` on `PATH`, then at `$CODEBASE_HOME/bin/codebase` (when that file exists), and runs `codebase hook run <name> "$@"`. If it finds none, it prints one line to standard error and exits 0 (`on_missing = "warn"`, the default) or exits 1 (`"fail"`). The policy is written into the dispatcher at install time from `[hooks] on_missing`; `hooks status` reports a dispatcher whose baked policy or version differs from the contract and the binary as stale.
- Events in this mission: `commit-msg` and `pre-commit`. `pre-push` is MIS-0095 and is neither installed nor accepted by `hook run` (exit 2, a clear message).
- `[hooks]` of the contract (the `Hooks` struct of `codebase-contract`, parsed today and read by nothing): each event is a list of **built-in steps**, `codebase:check` (is `check --staged`) and `codebase:commit-msg`. Any other string is a contract error with the next free code of the contract family, naming the entry and saying that other steps arrive with workflow steps (MIS-0094). When an event is absent, its default is the one built-in step that fits it (`pre-commit` runs `codebase:check`, `commit-msg` runs `codebase:commit-msg`). `[hooks] on_missing = "warn" | "fail"` is new. The JSON Schema `schema/codebase-1.json` is regenerated and its test is in step.
- Coexistence, with `--mode refuse` the default: a hook file that is not Codebase's (no marker) makes install stop, naming the file, the tool that owns it when one of these is recognised (pre-commit: its generated-by line; lefthook: the `LEFTHOOK` text of its scripts; husky: `core.hooksPath` ending in `.husky/_`) and the three ways out. `--mode chain` renames it to `<name>.codebase-previous` and the dispatcher runs it after Codebase's steps with the same arguments and its exit code counts. `--force` replaces it and keeps a backup `<name>.codebase-backup`. A `core.hooksPath` that another tool set is never rewritten without `--force`, and Codebase never edits `core.hooksPath` itself: it installs where git says the hooks are.
- `uninstall` removes only files that carry the marker and restores what install moved. Running `install` twice is a no-op; running it on a stale dispatcher refreshes it. `status` prints, per event, who owns the hook file, its version and whether it is stale, and `--json` gives the same.
- No network, no download, no prompt, never reads standard input. Library rules of `AGENTS.md`; no new dependency.
- The dispatcher's behaviour is tested on Unix by really running git in a temporary repository. On Windows the tests check placement and text, not execution; running the hook there is a post-merge note for the thread.

## Out of scope

Workflow steps in hooks, `scope`, `{files}` and the snapshot of the index (MIS-0094), `pre-push`, `budget`, `hooks stats`, `CODEBASE_SKIP` (MIS-0095), secrets (MIS-0096), `codebase setup` installing the dispatcher (MIS-0097), `post-checkout` and `post-merge`, importers from the other managers.

## Context

`design/17` sections 3, 4, 5, 9 and 10; DEC-0067, DEC-0068; `crates/codebase/src/check.rs` (`commit_message`, `--staged`), `crates/codebase-vcs/src/` (git access), `crates/codebase-contract/src/schema.rs` (`Hooks`), `docs/cli.md`, `docs/examples.md` (the `bad-commit-message` case).

## Spikes

**S1. The cost of an empty hook.** On a release build, in this repository, with nothing staged and a message file that is a valid Conventional Commit, measure 30 runs of `codebase hook run commit-msg FILE` and of `codebase hook run pre-commit` (wall clock, median and 95th percentile; a short script outside the repository, its text in the report) and the same through the dispatcher. Record the numbers and the largest contributor (contract load, model, process start) in the Log and in `docs/hooks.md`. Pass: the numbers are recorded. If the median of `commit-msg` through the dispatcher is over 1 second, the mission stops (`blocked`) and asks the owner, because the budget of DEC-0067 (`design/17` section 10) cannot be met by this path; between 300 ms and 1 s it continues and writes a note for the contract-load path.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | the cost of an empty hook is known | the numbers and the script in `work/runs/MIS-0090/`, the Log and `docs/hooks.md` |
| J1 | the contract reads `[hooks]` as built-in steps | `cargo nextest run -p codebase-contract` (a list with `codebase:check` passes, an unknown entry is an error with the entry named, `on_missing` values, unknown key refused) and `cargo nextest run -p codebase-contract --test json_schema` for the schema in step |
| J2 | `codebase hook run <event>` runs the steps | `cargo nextest run -p codebase --test hooks_cli`: `commit-msg FILE` gives the findings and exit code of `codebase commit-msg FILE` on the valid and invalid messages of the MIS-0003 fixtures; `pre-commit` equals `check --staged` on a staged conform file and on a staged `.env` (exit 1, same finding); `pre-push` and an unknown event exit 2; the defaults apply when `[hooks]` is absent |
| J3 | install, uninstall, status, coexistence | the same test binary, in temporary repositories: placement in a normal repository, in a linked worktree and with `core.hooksPath` set to a plain directory; refuse over a foreign hook (and over hand-made pre-commit, lefthook and husky fixtures, each recognised by name); `--mode chain` runs the previous hook after Codebase's and keeps its failure; `--force` leaves `.codebase-backup`; `uninstall` restores byte for byte; install twice changes nothing; a stale dispatcher is reported and refreshed |
| J4 | a real commit goes through the hooks | the same binary, on Unix: after `install`, `git commit` of a conform change succeeds, of a staged `.env` fails with the finding on standard error, with a bad message fails, with `--no-verify` succeeds, and with `codebase` removed from `PATH` it passes with the warning (and fails under `on_missing = "fail"`) |

## Stop when

- S1 gives a median over 1 second for `commit-msg` through the dispatcher: record the numbers and what costs, set `blocked`.
- `git rev-parse --git-path hooks` does not give a directory git will run hooks from on one of the three systems in CI: record the system and the output, stop.
- A recognised foreign hook cannot be told from a Codebase one without guessing: stop and record the two files.

## Log

- 2026-12-05 (coder): blocked before any code, on a contract defect. J1 makes any `[hooks]` entry other than `codebase:check` and `codebase:commit-msg` a contract error, but two valid fixtures hold the old command-line form: `tests/fixtures/contract/valid/forgeron.toml` (`commit-msg = ["codebase commit-msg"]`, `pre-push = ["codebase run check ..."]`) and `tests/fixtures/contract/valid/all-sections.toml` (`pre-commit = ["codebase check --staged"]`, `pre-push = ["codebase run check --affected"]`). They are read by `crates/codebase-contract/tests/parse.rs` (`valid_contracts_also_pass_the_dated_check`, `every_section_of_the_schema_parses`), `json_schema.rs` and several `crates/codebase/tests/` files. `tests/fixtures/` is not in `touches`. Needed from the owner: add `tests/fixtures/contract/valid/` (and `tests/golden/` if it also holds hook text) to `touches`, or decide that old-form entries stay valid until MIS-0094. Also open: `pre-push` is a field of `Hooks` but is neither installed nor run here; the fixtures use it, so J1 must say whether `pre-push` entries are validated now or left as they are.
- 2026-12-05 (owner decision, Ely, card in the project thread): `touches` widened to `tests/fixtures/contract/valid/` and `tests/golden/`. The two fixtures move to the built-in step form. `pre-push` entries are not validated in this mission (left as they are until MIS-0095), only `pre-commit` and `commit-msg` entries are checked. Status back to `ready`.
- 2026-12-05 (coder, restart after the owner decision): S1 first, on a release build of this repository (4 cores, nothing staged, message `feat: add a thing`), 30 runs each, script `work/runs/MIS-0090/s1-empty-hook.sh`. `codebase hook run` does not exist before J2, so this first measure uses what it will run, `codebase commit-msg FILE` and `codebase check --staged`, and a dispatcher written by the script (`PRELIM=1`). Process start (`--version`) median 3.8 ms, p95 6.5 ms; `commit-msg` median 42.9 ms, p95 47.2 ms; `check --staged` median 48.7 ms, p95 60.4 ms; through the dispatcher `commit-msg` median 43.6 ms, p95 61.1 ms, `pre-commit` median 45.5 ms, p95 57.9 ms. The `sh` of the dispatcher adds about 1 ms. About 39 ms of 43 is contract load, layer merge and the model (the index listing by `git ls-files`), process start is under 4 ms. Far under the 300 ms line and the 1 s stop. The same script is run again with the real `hook run` and dispatcher at the end of J4 and its numbers replace these in `docs/hooks.md` and the report.
- 2026-12-05 (coder): S1 again with the real commands (`hook run`, the dispatcher `hooks install` writes), release build, this repository, 30 runs: process start median 3.3 ms; `hook run commit-msg FILE` median 56.1 ms, p95 71.1 ms; `hook run pre-commit` median 55.9 ms, p95 70.6 ms; through the dispatcher `commit-msg` median 59.5 ms, p95 73.0 ms and `pre-commit` median 65.1 ms, p95 77.5 ms. These replace the first measure. Largest contributor: contract and model work, not process start: `check --contract` alone is 2.7 ms, and the same hook in a repository with a contract without `extends` is about 7 ms, so about 50 ms here is the layers, the model and the rules. `hook run` loads the contract twice (about 10 ms here), NB-0126 N1. Under 300 ms, so no note for the contract-load path is required. Numbers and script in `work/runs/MIS-0090/`, and in `docs/hooks.md`.
- 2026-12-05 (coder): J1 to J4 built, one commit per milestone, tests first (J4 tests passed as soon as J3 existed, they are the check of the dispatcher end to end). `[hooks]` entries of `pre-commit` and `commit-msg` are validated (CBK-0116, the next free code of the contract family 01xx), `pre-push` is not. The two fixtures use the built-in form for `pre-commit` and `commit-msg`. Decisions where the contract left room are in the report and NB-0126. Status `review`.
