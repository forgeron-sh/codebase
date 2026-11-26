# MIS-0015 report

Written by the orchestrator from the coder's final message: the coder's session could not create this file (the Write tool refused it). Nothing below was re-verified by the orchestrator.

## Commits (from 0061a46)

- `27ebeeb` tests of J1, for `--continue` and `--status`.
- `6abc11f` tests of J2, for `--abort` and the byte-identical state file.
- `af64851` the state file, `--continue`, `--abort`, `--status`.
- `8406ddf` mission Log, status set to `review`.

## Results reported by the coder

- `cargo fmt --all`: no change.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 540 run, 538 passed, 2 failed, 7 skipped. Both failures are in `xtask::j2` (`cargo_deny_check_passes`, `lint_selftest_passes`): `cargo deny` is not installed in the coder's shell ("no such command: deny"); CI runs them.
- The MIS-0015 tests (`update_continue`, `update_abort`, `update_cli`, 22 tests) passed three runs in a row.
- nextest was run as `~/.cargo/bin/cargo-nextest nextest run ...`, it is not found as a cargo subcommand in that shell.

## What the milestone checks cover

- J1: `update_continue` covers the state file and its schema, the refusal of a second `update`, the marker with file and line, the `README.md` edit, the untracked file, the successful finish, the broken rule, the `=======` heading underline, `--status` and the schemas.
- J2: `update_abort` covers `--abort` after the stop, after a partial resolution and after a `--continue` that failed on a finding; in each case `git status --porcelain` is empty and every file hash matches. It also covers the no-pending exit 1, a `.rej` sidecar, the flag exclusions and the state determinism.
- Schemas: a test fails if the committed schemas differ from the generated ones.

## Choices and deviations

- Error codes `CBK-0419` to `CBK-0424` are defined in `crates/codebase-update/src/state.rs`, not in `codebase-template` (outside `touches`). MIS-0013 may claim the same numbers: they may need renumbering at merge.
- `tests/expect/update/state.json` is not byte for byte what the command writes, beyond the `<policy>` replacement the contract allows: `start` is replaced by `<start>` (the developer repository's commit holds the lock, which holds the policy path), and the hash of `codebase.toml` in the pending answers is replaced too (the rendered file names the policy path). The other values were computed independently (a copy of the fixture policy with the same fixed dates, plus `sha256sum`) and match. Windows path escaping is untried.
- `update_cli::a_conflict_leaves_markers_and_the_bookkeeping_untouched` (a MIS-0012 test) compared the whole output with `conflict.txt`; it now expects `conflict.txt` followed by the new hint line. The coder says no assertion was weakened.
- The rule the J1 check breaks (`policy-title`) lives in `tests/fixtures/update/pending/`; putting it in `cli/` changed `· 0 rules` in `clean.txt`. The test repository also gets a `package.json` and a `README.md`. The finding names `POLICY.md`, already allowed, so that check shows the path is in `allowed` but not that it grows; a unit test of `State::allow` covers the growth.
- A key conflict (the `tools.toml` patch) leaves no marker or sidecar, so `--continue` cannot tell whether it was resolved and accepts the file as it is. `--status` keeps listing such conflicts until the update finishes.
- `--continue` stages everything for the `codebase check` run (the rules read the index), then restores the index.
- After a failed `--continue`, a later `--continue` does not flag `codebase.toml`, the lock or the answers, because it recognises the texts it wrote. The state also gains the paths of error findings in `allowed`.
- `--abort` restores the paths in the state, the conflicted and allowed paths, the sidecars and the three bookkeeping files, all read through `git`. A file edited outside the state is left alone and listed on its last line.
- Not tried: the "git reads other line endings on Windows" stop condition (tests use `autocrlf=false`, the repository has `eol=lf`); macOS and Windows.

## Main files

`crates/codebase-update/src/state.rs`, `crates/codebase-vcs/src/worktree.rs`, `crates/codebase/src/pending.rs`, `crates/codebase/src/update.rs`, `crates/codebase/src/check.rs`, `crates/codebase/src/main.rs`, `schema/codebase-update-state-1.json`, `schema/codebase-update-status-1.json`, `tests/expect/update/state.json`, `tests/expect/update/status-pending.json`, `tests/expect/update/status-none.json`, `crates/codebase/tests/update_continue.rs`, `crates/codebase/tests/update_abort.rs`.
