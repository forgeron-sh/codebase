# MIS-0059 report (coder)

## What I built

- **J1.** `publish` of `release.yml` is held to an allowlist (`xtask/tests/release_workflow.rs`). A script may run only `set`, `test`, `[`, `ls`, `wc`, `sha256sum`, `grep`, `cut`, `printf`, `echo` and `gh release create`; a command is read outside quotes, comments and separators (`;`, `&`, `|`, parentheses, braces, new lines). The checker refuses any other first word (a path, a variable, `perl`, `awk`, `find`, `.`, `xargs`...) and, anywhere in the script, a command or process substitution, a backtick, a redirection, a here-document and the words `GITHUB_ENV` and `GITHUB_PATH`. It also holds the job to a list of keys (no `defaults`, `container`, `env`, `services`, `if`), `shell:` absent or `bash`, a step environment of `GH_TOKEN` and `TAG` only, a top-level environment of the committed keys, `working-directory` equal to `dist`, and the download inputs fixed (`name: release`, `path: dist`). The committed `Check the files` step used `cd`, `find` and `if`: it is rewritten with `working-directory: dist`, `ls -A | wc -l | grep -qx 2`, `test -f` twice, `grep`, `sha256sum --check`. I ran the rewritten script by hand on a good, an extra-file and a tampered directory (passes, then fails twice).
- **J2.** The install step of `check.yml` reads the checksum file as exactly one non-empty line, `<hex>  <asset>` or `<hex> *<asset>`, and refuses any other count or name. A tag outside the allowed set gets its own step, which fails with a message that names the tag (characters that could end the message or open an expression are shown as `?`) and the rule. The first character must be a letter or a digit, as the run-time pattern says.
- **J3.** `actions/checkout` is pinned by `11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2` (the commit `git ls-remote` returns for the tag `v4.2.2`; the Stop-when did not fire). `base` is 1.4.0 with a CHANGELOG entry. The `shop-v2` update fixture (which was 1.4.0) is now 1.5.0 with its CHANGELOG and template (it keeps the 1.4.0 changes of the tree, only the checkout line is not pinned there), and the tests, expected outputs, the golden GUIDE and `docs/update.md` that quoted 1.3.0 to 1.4.0 follow. `cargo xtask shop` regenerated `examples/`, `codebase lock` rewrote the root `codebase.lock`.
- **J4.** CHANGELOG of `base`, `docs/release.md`, `docs/update.md`, `docs/ci.md`; NB-0110 N4 and NB-0111 N1, N2, N4, N6, N7 marked in the notebook.

## Milestones and checks

| Id | Check |
| --- | --- |
| J1 | `release_workflow`: `publish_runs_only_the_commands_of_its_allowlist` (14 bypasses of review 2 and more, with and without `shell: bash`), `publish_still_refuses_what_the_denylist_refused`, `publish_accepts_the_commands_of_its_allowlist`, `publish_with_another_shell_fails`, `publish_with_another_environment_fails`, `the_committed_workflow_passes`. The new cases were committed first and fail on the old checker (all three keys of the first commit: the bypasses, the shells, the environment passed with 0 problems; I printed them on the old checker before the fix). |
| J2 | `ci_install`: `the_binary_spelling_of_sha256sum_is_accepted`, `a_checksum_file_of_two_lines_or_of_another_name_is_refused`, `a_bad_tag_gets_a_message_that_names_it_and_the_rule`; the golden `check-from-release.yml`. The three failed on the old template when committed. |
| J3 | `check_workflow::every_action_of_the_generated_check_yml_is_pinned_by_a_commit` (template, goldens, both examples), the goldens, `cargo xtask shop --check` clean, `codebase check` at the root exits 0, `base_layer_update` and `rust_layer_update` follow 1.4.0. |
| J4 | Documents and notebook; the workspace gate is the CI's. |

## What I decided where the contract left room

- The contract allows `cd` and `find` nowhere: its allowlist is the one in the Constraints, so I rewrote the committed step rather than widen the list.
- I added `working-directory` (value `dist` only) and the ban of `GITHUB_ENV`, `GITHUB_PATH`, redirections and substitutions: they are ways to change what a later command is without being a command.
- `layers/base` is 1.4.0 as the contract says (a new minor version); the `shop-v2` fixture, which stood at 1.4.0 as a simulated future version, moved to 1.5.0 so that the update tests still have something to update to. That fixture and its expected outputs are inside `tests/`.

## What I could not do

- The contract's fourth Constraint (a line from `codebase update`) needs `crates/codebase/src/update.rs`, outside `touches`: it is documented only (CHANGELOG of `base`, `docs/update.md`), as the contract says.
- A test changed after its commit: `base_layer_update::update_from_base_1_1_0_without_rust_adds_only_the_install_step` now expects the pinned checkout line (the intended change of 1.4.0); no assertion was loosened.
- Local runs were targeted: `release_workflow`, `ci_install`, `check_workflow`, `base_layer_update`, `rust_layer_update`, `update_shop`, `shop_*`, `dogfood`, `replayable_source`, `new_cli`, `update_cli`. The workspace tests are the CI's.
