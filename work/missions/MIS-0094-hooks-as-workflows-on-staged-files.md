+++
id = "MIS-0094"
title = "A hook's steps are tasks and workflows run by the runner on the staged files, file-wise steps see a snapshot of the index, and a chained hook that git would not run no longer breaks every commit"
initiative = "INI-0013"
status = "review"
depends_on = ["MIS-0090"]
decided = ["DEC-0067", "DEC-0068", "DEC-0056", "DEC-0057", "DEC-0058", "DEC-0060", "DEC-0065"]
touches = ["crates/codebase/src/hooks.rs", "crates/codebase/src/main.rs", "crates/codebase/src/check.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/exec.rs", "crates/codebase/tests/", "crates/codebase-contract/src/", "crates/codebase-contract/tests/", "crates/codebase-plan/src/", "crates/codebase-plan/tests/", "crates/codebase-run/src/", "crates/codebase-run/tests/", "crates/codebase-rules/src/when.rs", "crates/codebase-rules/tests/when.rs", "crates/codebase-vcs/src/", "crates/codebase-vcs/tests/", "crates/codebase-cache/src/", "crates/codebase-cache/tests/", "Cargo.lock", "schema/codebase-1.json", "tests/fixtures/contract/", "tests/fixtures/run/", "tests/fixtures/plan/", "tests/golden/", "tests/expect/", "docs/hooks.md", "docs/cli.md", "docs/plan.md", "docs/run.md", "docs/cache.md", "design/17-git-hooks-and-secrets.md", "work/initiatives/INI-0013-git-hooks-and-repository-hygiene.md", "work/notebook/", "work/runs/MIS-0094/", "work/flow-log.md"]
risk = "T2"
needs_owner = []
+++

## Objective

`[hooks.pre-commit]` and `[hooks.commit-msg]` accept the table form `steps = [...]` with the steps of a workflow (strings and tables, `needs`, `matrix`, `when`), run by the same scheduler, cache and report as `codebase run`. A step may carry `scope = "staged"`, and a task may carry a `staged` variant: the task then runs once with `{files}`, the staged paths that match its glob, on a snapshot of the index. `when` knows `hook` and `staged`. A hook that runs a whole-project step says in one line when the working tree differs from the index. A step with `fix = "restage"` re-adds a file it fixed only when that file has no unstaged hunk. The working tree is never stashed. The dispatcher no longer runs a chained hook that git itself would not run (NB-0126 N9).

## Why

DEC-0067 (accepted 2026-12-05) makes a hook a workflow with a hook context. MIS-0090 shipped the dispatcher and two built-in steps; this mission is the part that makes a hook useful for formatting and linting: staged-file scope, correct on a partially staged file. It is the T2 half of the staged work (it writes into the working tree for `fix = "restage"`). Capability steps (`{ capability = "format" }`) need the engine runner of MIS-0098 and are not in this mission; they are added to the same step table by the mission that needs them (MIS-0096 for `secrets`, MIS-0098 for the rest). NB-0126 N1 (the double contract load) and N9 are fixed here because this mission reshapes the step code.

## Constraints

- Steps are references to tasks and workflows of the contract, never a new command (DEC-0067). Built-in steps `codebase:check` and `codebase:commit-msg` keep their MIS-0090 meaning. The list form of MIS-0090 (`pre-commit = ["codebase:check"]`) stays valid and means `steps = [...]` with nothing else set. Each step is validated at load: it names a task or workflow that exists (the code of the workflow family for a missing target), `scope` is `staged` or `project` or `all`, `fix` is `restage`, an unknown key is an error. The next free codes of the contract family are used; the report says which.
- `when` gains the names `hook` (the event, a string) and `staged` (`staged.any(glob)`, `staged.all(glob)`, `staged.count`) next to `ci`, `git`, `platform`, `affected` (DEC-0058). Outside a hook run, `hook` is the empty string and `staged` is empty. A name outside the API stays an error (CBK-0362). `when` is evaluated once, before the run, from the index.
- A task with a `staged` variant (`staged = { glob = "**/*.rs", run = "rustfmt --check {files}" }`) opts in. A step with `scope = "staged"` runs the variant once per project with matching staged files, with `{files}` replaced by the matching paths relative to the project, split in chunks under the OS argument limit (and under a fixed 32 KiB of arguments so the test is portable). A task with no `staged` variant ignores `scope = "staged"` and runs whole-project for each project with a staged file, and the hook says so once. `{files}` is not a shell string: the command is Codebase's own parsed command line, each path one argument (no quoting problem, a path with a space or a leading `-` is safe; a leading `-` is passed after `--` only if the variant writes it).
- File-wise steps run on a snapshot: `git checkout-index` of the matching staged blobs into a temporary directory under the hook's own scratch area, removed on exit and on a signal, the commands run there with the project's relative layout. Whole-project steps run on the working tree. When the working tree differs from the index for a path under a project a whole-project step runs in, the hook prints one line (`<step> saw N unstaged change(s); the commit may differ`) and still runs. The working tree is never stashed or rewritten by a hook except by `fix = "restage"` below. `[hooks.pre-commit] strict_index = true` makes whole-project steps also run on a full snapshot (all tracked files of the index).
- The cache key of a staged run is the command with `{files}` unexpanded, the digests of the listed files (read from the snapshot) and the toolchain, like any task (DEC-0060). The list of paths is not part of the key beyond those digests. A spike (S1) checks that a second run with the same staged content is a hit.
- `fix = "restage"`: the step runs the fixing command on the snapshot (the task's `staged.run` is expected to write); after it, for each file whose content changed: if the file in the working tree is byte for byte the staged blob, the fixed content is written to the working tree (atomically) and `git add`ed; if it has unstaged changes, nothing is written, the hook fails with the unified diff of the fix and the exact command to apply it, exit 1. A file the fixer did not change is untouched. A fix that deletes or renames a file is a failure. The write goes through the existing atomic write code of `codebase-template`; it never follows a link (DEC-0046 rules).
- The hook runs the same planner and runner as `codebase run` (`crates/codebase-plan`, `crates/codebase-run`): same report, same exit codes (1 a task failed, 2 contract, 4 environment), same `--no-cache`, `--json`. The contract is loaded once per hook run and handed down (NB-0126 N1).
- NB-0126 N9: the dispatcher runs `<name>.codebase-previous` only when `[ -x ]`. `hooks install --mode chain` over a file that is not executable stops with a message (exit 1, nothing moved) naming the file and `chmod +x`. A test builds a non-executable foreign hook and commits through git.
- A commit-msg hook with table steps runs them with the message file path as `{message}` in a step's command only through the built-in `codebase:commit-msg`; tasks do not receive the message file in this mission.
- Never reads standard input, never the network, no prompt. Library rules of `AGENTS.md`. New third-party dependencies: none expected (a temporary directory type already exists in the workspace; if a new crate is needed, pin it exactly, say why in the report, and use no GPL/AGPL/LGPL crate).
- Unix tests run real git in temporary repositories. On Windows the tests cover contract parsing and command building; hook execution there stays a post-merge note for the thread.

## Out of scope

`pre-push` and `budget`, `hooks stats`, `CODEBASE_SKIP`, `hooks run --all-files` and `--from/--to` (MIS-0095). Capability steps (`capability = ...`, `capabilities = "fast"`). Secrets (MIS-0096). The hooks-subset-of-ci rule, `codebase setup` installing the dispatcher, `post-checkout` and `post-merge` (MIS-0097). Importers from other hook managers. A daemon.

## Context

`design/17` sections 3, 4, 6, 9, 10; DEC-0067, DEC-0068, DEC-0058 (the CEL names), DEC-0060 (cache key); `docs/hooks.md` (MIS-0090), `docs/plan.md` (steps as tables), `docs/run.md`, `docs/cache.md`; `crates/codebase/src/hooks.rs`, `crates/codebase/src/main.rs` (`run`), `crates/codebase-plan/src/graph.rs`, `crates/codebase-run/src/schedule.rs`, `crates/codebase-rules/src/when.rs`; `work/notebook/NB-0126-mis-0090-leftovers.md`.

## Spikes

**S1. A staged run is a cache hit.** In a temporary repository with a `fmt` task that has a `staged` variant, stage two files, run the hook twice, and record that the second run is a hit and that touching only an unstaged file or only a different staged file changes the key as expected. Pass: the observations are written in the Log. If the key cannot be made stable with the list left out, record why and use the list in the key; that is allowed, and the report says so.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| S1 | a staged run's cache behaviour is known | the Log and `work/runs/MIS-0094/` |
| J1 | the contract reads `[hooks.<event>]` tables, `scope`, `fix`, the `staged` task variant, and `when` knows `hook` and `staged` | `cargo nextest run -p codebase-contract` (table and list forms, each error with its code and line, `schema/codebase-1.json` in step via `--test json_schema`), `cargo nextest run -p codebase-rules --test when` (`staged.any`, `all`, `count`, `hook`, unknown name still CBK-0362) |
| J2 | `codebase hook run pre-commit` runs table steps through the planner and runner, loading the contract once | `cargo nextest run -p codebase --test hooks_cli` (a task step, a workflow step, `needs`, `when` skipping a step, exit codes and report equal to `codebase run` of the same steps, the built-in steps unchanged, the list form unchanged) |
| J3 | file-wise steps run on a snapshot of the index with `{files}` | the same binary: a partially staged file (`git add -p` fixture) is checked as staged, not as in the working tree; a path with a space is one argument; chunking over 32 KiB of paths; the temporary directory is gone after success, failure and a killed hook; the staged run is a hit the second time (S1); a whole-project step that saw unstaged changes prints the line; `strict_index` |
| J4 | `fix = "restage"` and N9 | the same binary: a fixer on a file with no unstaged hunk is re-staged and the commit contains the fix; on a file with an unstaged hunk the hook fails with the diff and the working tree is byte for byte unchanged; a deleting fixer fails; `--mode chain` over a non-executable hook is refused, and a previous hook that is not executable is not run by the dispatcher, with a real `git commit`; the dispatcher text test is updated |

## Stop when

- The snapshot of a file-wise step cannot give a command the relative layout it needs (a tool that needs the whole project beside the files): record the tool and the case, keep `scope = "staged"` for tools that do not, and stop if the milestone J3 line cannot be true.
- `fix = "restage"` would have to write into a file with unstaged hunks to satisfy a check: stop and record it, never write into it.
- The planner or runner needs a change outside `touches` to run a hook's steps: set the mission `blocked` and name the file.

## Log

- 2026-12-05, coder (second run, the first was cut off by a usage limit and left a WIP commit that did not build): the WIP was made to build (two name clashes, one in `check.rs`), the J1 tests of that commit pass, J2 to J4 tests written in `hooks_cli`, the code finished.
- S1 passed. In a temporary repository with a `fmt` task that has a `staged` variant: the second run with the same index is a hit; an unstaged change to a file that is not staged is still a hit; staging another file is a miss. The key could not be made stable without a list: the cache selects its inputs from the working tree and refuses a task without inputs (no key), and `crates/codebase/src/cache/` is outside `touches`. So the key holds the command, which carries a digest of the variant, the project and the content of the staged files (read from the snapshot), plus the listed files as they are in the working tree. Consequence: an unstaged edit of a listed file is a miss, never a wrong hit. A path with a glob character leaves the task uncached. A `fix = "restage"` step is never cached (a hit would skip the fix).
- New codes of the contract family: CBK-0117 (hook `scope` or `fix`), CBK-0118 (`staged` variant); a step that names nothing is CBK-0539 of the workflow family. NB-0126 N1 and N9 fixed.
