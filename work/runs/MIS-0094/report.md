# MIS-0094 report (coder)

## What was built

The first coder run was cut off by a usage limit and left a WIP commit that did not build (two name clashes in `hooks.rs`, one in `check.rs`). This run made it build, wrote the missing J2 to J4 tests, and finished the code.

Contract (`codebase-contract`): `[hooks.<event>]` takes the table form `steps = [...]` (strings and tables with `needs`, `matrix`, `when`, `scope`, `fix`) and `strict_index`; the list form of MIS-0090 is the same with nothing else set. A task has a `staged = { glob, run }` variant. New codes: CBK-0117 (a hook `scope` or `fix` that is not allowed) and CBK-0118 (a malformed `staged` variant); a step that names nothing is CBK-0539 of the workflow family, and CBK-0116 stays for a `codebase:` entry that is no built-in step. `schema/codebase-1.json` is regenerated (and was merged with `origin/main`, which added `forbids_content`).

`when` (`codebase-rules`): `hook` and `staged` (`any`, `all`, `count`), the unknown name still CBK-0362.

`codebase-vcs`: `staged_existing`, `unstaged_paths`, `checkout_index`, `checkout_all`, `add_paths`, `git_path`, `diff_files`.

`codebase` (`hooks.rs`, `plan.rs`, `check.rs`, `main.rs`): `hook run` loads the contract once and hands it down (NB-0126 N1); a stretch of task and workflow steps between built-in steps becomes one workflow `<event>-<n>` planned and run by the same planner and runner as `codebase run` (same report, exit codes, `--no-cache`, `--json`). The plan is shaped by the hook: only projects with a staged file run, a `scope = "staged"` task with a `staged` variant becomes `codebase hook exec DIGEST`, which runs the variant in a snapshot made with `git checkout-index` under `.git/codebase-hook/` (removed at the end, on failure and on a signal; stale ones swept by the next run), with `{files}` as one argument per path in chunks of 32 KiB. A whole-project step prints `<step> saw N unstaged change(s); the commit may differ`; `strict_index` runs them on a snapshot of the whole index. `fix = "restage"` writes a fixed file back (atomic, never through a link) and `git add`s it only if it has no unstaged change; otherwise it prints the diff and the command and exits 1, writing nothing; a fixer that deletes a file fails. NB-0126 N9: the dispatcher runs the previous hook only when `[ -x ]`, and `hooks install --mode chain` over a non-executable file stops (exit 1, nothing moved, names `chmod +x`).

Docs: `docs/hooks.md` (new section, errors table), `docs/cli.md`, `design/17` as-built note.

## Milestones and checks

| Line | Check |
| --- | --- |
| S1 | the mission Log; `a_staged_run_is_a_hit_the_second_time_and_the_key_follows_the_staged_content` |
| J1 | `cargo test -p codebase-contract` (`hook_steps`, `hooks`, `json_schema`), `cargo test -p codebase-rules --test when` |
| J2 | `hooks_cli` `steps::`: a task and a workflow step with `needs`, a `when` that skips, exit codes and summary equal to `codebase run`, the built-in steps and the list form unchanged, CBK-0539 |
| J3 | `hooks_cli`: partially staged file checked as staged, a path with a space and a leading `-`, 300 long paths in chunks, snapshot gone after success, failure and a SIGTERM, hit on the second run, the unstaged line, `strict_index` |
| J4 | `hooks_cli`: restage with a real `git commit`, an unstaged hunk (diff, command, working tree and index unchanged), a deleting fixer, `--mode chain` over a non-executable hook, a non-executable previous hook not run by a real commit |

## Decisions where the contract left room

- The cache selects inputs only from the working tree and refuses a task with no inputs, and `crates/codebase/src/cache/` is outside `touches`. So the key of a staged run holds the command with a digest of the variant, the project and the staged content (read from the snapshot), plus the listed files of the working tree. The list of paths is in the key only through those. An unstaged edit of a listed file is a miss (never a wrong hit). A path with a glob character is uncached. A `fix = "restage"` step is never cached (a hit would skip the fix; found by a real-commit test). NB-0127 N1.
- Only projects with a staged file run a step.
- A `staged.run` must write `{files}` as a word of its own.

## Tests changed

`an_entry_that_is_no_step_is_a_contract_error_for_hook_run` (MIS-0090) expected CBK-0116 for `codebase check --staged`; the contract now says a step names a task or workflow, so it is CBK-0539. The J1 tests of the WIP commit (`hooks.rs` renamed one test) were kept.

## Not done

Hook execution on Windows is not tested (Unix only, as the contract said). Workspace tests, `cargo deny` and `xtask lint-selftest` were not run (the gate's). Targeted runs passed: `codebase-contract`, `codebase-rules`, `codebase-vcs`, `codebase-plan`, `codebase-run`, and in `codebase` `hooks_cli`, `plan_cli`, `plan_steps`, `plan_matrix`, `check_cli`, `check_workflow`, `contract_cli`, `cache_run`, `exec`, `explain_hash`, `dogfood`.
