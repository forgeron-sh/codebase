# MIS-0039 fix round 1 (coder)

From `be8283c`, on the local branch `worktree-agent-ac579a1b7760bc149`; nothing pushed, no pull request. Linux only.

## B1: a workspace in a subdirectory of the repository

Cause, as the review says: the changed paths were relative to the git root, the model's to the workspace, and `GitSource::at_commit --full-tree` read the root's `codebase.toml` as the contract at the merge base.

Fix (`8e64a75`, `crates/codebase-vcs` only; the binary and `codebase-plan` are unchanged):

- `history::prefix` reads `git rev-parse --show-prefix`. `changed_paths` makes every path relative to the workspace: stripped of the prefix when under it, otherwise led by one `../` per level of the prefix. Such a path matches no input of a project (a supported glob never leaves the workspace, `join` refuses it and the entry becomes unsupported), so it reaches only the tasks with no inputs or with an unsupported entry, plus, through the owner lookup, a root project `.` if there is one: over-selection, never a miss.
- `git ls-files --others` gets the pathspec `:/` (from a subdirectory it listed only the files under it), and every command runs with `-c diff.relative=false` (that setting would print only the paths under the directory, relative to it).
- `GitSource::at_commit` keeps only the files of the tree under the prefix, relative to it, as `GitSource::open` does for the index: the contract, the lock and the manifests at the merge base are the workspace's own.

I chose re-rooting over a refusal: `plan` already accepts the layout, and the result is the same plan as at the root (checked against the existing golden).

## Checks

Test commit `2ee0137`, before the fix:

- `affected_cli::a_workspace_in_a_subdirectory`: the fixture as `ws/` of a repository, with an outer `codebase.toml` and without. A committed change in `ws/` gives the `affected-input` golden byte for byte (text and JSON), and an uncommitted change plus an untracked file in `ws/` are seen. It failed before the fix and passes after.
- `affected_cli::a_change_outside_the_workspace`: an edited and a new file outside `ws/` give `changed = ["../new-outside.md", "../outside.md"]`, and exactly the no-input and unsupported-input tasks. It failed before the fix and passes after.
- New unit tests: `history::tests::paths_relative_to_a_workspace` and `tests::the_files_under_a_prefix` (in `codebase-vcs`, with the fix).

## Non-blocking items done

- `docs/plan.md` (`d6a3831`): the paths are relative to the workspace, and a path outside it starts with `../`. The limits now list files inside submodules (only the gitlink path is reported), `skip-worktree` and `assume-unchanged` files, and ignored files a task reads.
- The usage-error test `affected_and_base_go_together` now asserts clap's exact message `error: one or more required arguments were not provided`. Before the code, clap's message was `error: unexpected argument found`, so the test can now fail there.
- `plan_cli`'s codes check asserts again that the first code is CBK-0517.
- The quadratic cost (4,000 tasks x 4,000 changed paths) is left for the notebook, as asked.

## Results (Linux, local)

`cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. `cargo nextest run --workspace --locked`: 1221 passed, 9 skipped.

## Not verified

- CI has not run.
- `git rev-parse --show-prefix` prints the prefix unquoted. A directory name containing a newline is not supported: such a prefix would not match, and every path would come out as a `../` path. That over-selects (only the no-input and unsupported tasks would be affected) rather than misses through inputs, but the definition and model at the merge base would then be empty, and every task falls back to rule 6. Not tested.
