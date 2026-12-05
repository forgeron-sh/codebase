# MIS-0090 report (coder)

## What was built

`codebase hooks install` writes one POSIX `sh` dispatcher for `commit-msg` and `pre-commit` where `git rev-parse --git-path hooks` says (run in the root of the working tree, through a new `codebase_vcs::hooks_location`), so `core.hooksPath` and linked worktrees are honoured and `core.hooksPath` is never edited. The dispatcher looks for `codebase` on `PATH`, then at `$CODEBASE_HOME/bin/codebase`, runs `codebase hook run <event> "$@"`, and when it finds none prints one line and passes or fails as `[hooks] on_missing` said at install time. A `.codebase-previous` next to it runs afterwards with the same arguments and its exit code counts. `codebase hook run commit-msg FILE | pre-commit` runs the built-in steps (`codebase:commit-msg`, `codebase:check`) with the output and exit code of `codebase commit-msg FILE` and `codebase check --staged`. `hooks uninstall` removes only marked files and renames back what install moved, `hooks status [--json]` says per event who owns the file, its version, and whether it is stale (the file is not the text this binary writes for the contract now).

The contract (`codebase-contract`): `Hooks` gains `on_missing` (`OnMissing`: `warn` default, `fail`); the entries of `pre-commit` and `commit-msg` must be built-in steps, else CBK-0116 at the entry's line; `pre-push` is kept as written and not validated (owner decision). `HookEvent`, `HookStep`, `hook_steps` (with the defaults) and `hook_on_missing` are the API. `schema/codebase-1.json` is regenerated. The fixtures `forgeron.toml` and `all-sections.toml` moved to the built-in form for `pre-commit` and `commit-msg`; their `pre-push` lines are as they were. `tests/golden/` holds no hook text and was not touched.

Docs: `docs/hooks.md` (new), a short section in `docs/cli.md`, a note in `design/17` section 4.

## Milestones and checks

| Id | Check | Where |
| --- | --- | --- |
| S1 | numbers and script in `work/runs/MIS-0090/`, the Log and `docs/hooks.md` | `s1-empty-hook.sh`; empty hook 56 ms median, 71 ms p95 (commit-msg, pre-commit), 60 to 65 ms through the dispatcher, process start 3 ms |
| J1 | `cargo test -p codebase-contract --test hooks` and `--test json_schema` (nextest is not installed here, `cargo test` was used) | `crates/codebase-contract/tests/hooks.rs`: built-in list passes, defaults, unknown entry is CBK-0116 naming the entry with its line, `codebase:commit-msg` in `pre-commit`, `pre-push` not validated, `on_missing` values and refusals, unknown key, fixtures in the built-in form, committed schema; `json_schema.rs` checks the schema is in step |
| J2 | `cargo test -p codebase --test hooks_cli` (J2 tests) | `hook run commit-msg` equals `commit-msg` on valid and invalid messages and a missing file, `pre-commit` equals `check --staged` on nothing, a conform file and a staged `.env` (exit 1, same finding), `pre-push` and unknown events exit 2, defaults and explicit steps, CBK-0116 exit 2 |
| J3 | the same binary (J3 tests) | normal repository, linked worktree, `core.hooksPath` plain directory and a directory that does not exist, not a repository (exit 4), refusal over a hand-made, pre-commit, lefthook and husky hook (each named), `--mode chain` runs the previous hook after Codebase's and keeps its failure, `--force` keeps `.codebase-backup`, uninstall byte for byte for both, install twice rewrites nothing (bytes and mtime), stale by version and by baked policy reported and refreshed, usage errors, `status` text and JSON, uninstall without a valid contract |
| J4 | the same binary (J4 tests, Unix) | a real `git commit` after install: conform passes, a staged `.env` fails with the finding on standard error, a bad message fails, `--no-verify` passes, no `codebase` on `PATH` warns and passes, fails under `on_missing = "fail"`, `$CODEBASE_HOME` found |

Targeted runs only: `cargo test -p codebase-contract`, `-p codebase-vcs`, and `-p codebase --test hooks_cli --test contract_cli --test check_cli`, all green. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. The workspace tests are CI's.

## Tests fixed after their commit

All in `crates/codebase/tests/hooks_cli.rs`, none loosened: two shadowed bindings (`repo` the helper and `repo` the variable, the helper was then renamed `make_repo`) that kept the file from compiling, committed in the J2 tests commit and fixed by two follow-ups; and the `.env` fixture, which was at the repository root where `check --staged` looks at projects with a staged file only and found none, moved to `apps/web/.env` in a `kind:app` project. The J4 tests passed at once because J3 already gave the whole path; they were written against the contract, not to match the code.

## Decisions where the contract left room

- `codebase:commit-msg` in `pre-commit` is CBK-0116 (no message exists before the commit). `codebase:check` is allowed in both events. An empty list is the default. See NB-0126 N2.
- CBK-0116 is the next free code of the contract family 01xx (0115 was the last, 0120 and 0121 are the locks); 0580 to 0599 are reserved to observe.
- Refusals and a stopped install are exit 1, environment problems exit 4, contract and usage 2. `--force` with `--mode chain` is a usage error. A `.codebase-previous` or `.codebase-backup` that already exists stops the install.
- Husky's `.husky/_` as `core.hooksPath` stops install without `--force` in every mode, even when no file is there.
- `hook run` prints no header of its own, so its output is exactly the command's. It loads the contract twice (NB-0126 N1).
- `uninstall` restores `.codebase-previous` first, then `.codebase-backup`.

## What was not done

- No Windows execution of a hook (the mission asks for placement and text only; a post-merge note for the thread, NB-0126 N6).
- `pre-push`, `scope`, `budget`, `CODEBASE_SKIP`, secrets, `codebase setup` installing the dispatcher: later missions, as the contract says.
- A reviewer has not run. Leftovers are in `work/notebook/NB-0126-mis-0090-leftovers.md` (NB-0123 was taken by three parallel threads, MIS-0091 to MIS-0093, so this note is NB-0126).
