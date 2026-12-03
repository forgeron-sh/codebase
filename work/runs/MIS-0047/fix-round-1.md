# MIS-0047 fix round 1 (coder)

From the review (`review.md`, verdict valid). The orchestrator asked for F1, F2, F5 and F12, tests first. D1 to D4 are owner decisions and are written in NB-0095, unchanged.

Commits: `a3f41c0` (tests), `da4a7ef` (fixes, lock, examples), then the bookkeeping commit (this file, NB-0095, mission Log). The tests commit was run on the code before the fix (the tree at `a3f41c0`, whose code is that of the review): the 5 checks below failed there, and they pass after `da4a7ef`.

## F1: the `Next:` line works when followed as printed

`crates/codebase/src/scaffold.rs`: the line is now `Next: cd demo && git init && codebase add crate <name> && git add -A && codebase run check`. The crate is added before `git add -A`, so it is tracked when `run check` reads the workspace.

Check: `crates/codebase/tests/rust_layer_tasks.rs::the_next_line_of_new_works_when_followed_as_printed`. For `rust-workspace` and `polyglot-monorepo`, it takes the line `codebase new` printed, replaces `<name>` with `utils`, and runs it with `/bin/sh -c`. The run uses a cleared environment, a PATH holding only the test's `codebase` binary, `/usr/bin:/bin` and rustup's cargo, with the real git and cargo. It expects exit 0 and `ok` for `crates/utils#fmt`, `#clippy` and `#test`. Before the fix: exit 1 (CBK-0522, the crate untracked).

## F2: no false file line when upstream changed only a kept table

`crates/codebase-update/src/ownership.rs`: when the key merge leaves the file as it is, while upstream changed it (`o != n`) and a table was kept, the outcome is `Kept` with a new `Reason::KeptTables` (`kept-tables`) instead of `UpstreamUnchanged`. `crates/codebase/src/update.rs` prints no file line for it, only the `kept <key> of <file>: ...` lines. A release that changes the kept table and something else still gives `merged <file> (local + upstream, no conflict)` plus the kept line, as before.

Checks:
- `rust_layer_tasks.rs::a_kept_table_is_said_remembered_and_given_back_when_the_owner_deletes_it`, step `v9.0.0`. That release changes only the layer's `fmt`, the v1.2.0 to v1.4.0 case of the review. The step now asserts that no line says `codebase.toml (yours, unchanged upstream)`. Before the fix, that line was printed.
- `crates/codebase-update/tests/patch_keys.rs::a_recorded_table_stays_the_owners_at_the_next_release_and_is_said_again`, which asserts that the reason is not `UpstreamUnchanged`. The `assert_eq!(outcome.reason, Reason::KeptTables)` was added in `da4a7ef`, after the tests commit, because the variant did not exist yet. It strengthens the test and weakens nothing.

## F5: the pending status does not say "recorded"

`crates/codebase/src/pending.rs`: while an update is pending, the text says `kept      tasks.fmt of codebase.toml: your table, will be recorded in .codebase/answers.toml`. With no update pending it still says `recorded in`. The JSON is unchanged.

Check: `rust_layer_tasks.rs::a_pending_update_says_the_kept_tables_will_be_recorded`. The owner's `fmt` is recorded, then the owner pins another toolchain. A release changes both the `fmt` script and the same line of `rust-toolchain.toml`, so the update stops on a conflict there. `update --status` must then print the `will be recorded` line and no `table, recorded in`, and `--json` lists the table. Before the fix the text said `recorded in`. The test needed a small helper, `release_with`, to edit a second file of the layer in a release.

## F12: a `locate-project` answer that is not one stops the lookup

`layers/rust/files/codebase.toml.j2`, in the `fmt`, `clippy` and `test` scripts, right after `cargo locate-project`:

```sh
case "$manifest" in
  '{"root":"'*) ;;
  *) echo "cargo locate-project gave no manifest path in $(pwd): '$manifest'" >&2; exit 1 ;;
esac
```

Before, an empty answer selected the first package of the workspace. The rust layer stays 1.2.0, since it is not released; its CHANGELOG entry says it. `codebase.lock` was re-pinned with `codebase lock`, and `examples/` was regenerated with `cargo xtask shop`. The line of the expired waiver in `tests/expect/shop/expired-waiver.json` moved from 207 to 219, because each script is 4 lines longer.

Check: `rust_layer_tasks.rs::the_lookup_refuses_what_is_not_a_locate_project_answer`. It runs the lookup, taken from the template, under `sh` with a fake `cargo` script. The fake's `locate-project` prints nothing in one case and a bare path in the other, and its `metadata` prints the hand-written metadata of the awk test. The test expects exit 1, empty stdout, and a message naming `cargo locate-project`. This needs no real cargo. Before the fix: exit 0 with `lib-first`, the first package.

## Docs

`docs/update.md`:
- a release that changes only the kept table gives only the `kept` line;
- the pending status says `will be recorded`.

## Runs

All with `CARGO_TARGET_DIR` inside the worktree:
- `cargo fmt --all --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 1449 passed, 10 skipped.
- `rust_layer_tasks` 3 times in a row: 17/17 each time.
- `merge_differential --run-ignored only`: passed.
- `cargo xtask shop --check`: exit 0.
- `codebase check` of this repository: conform.
- The awk tests still ran under original-awk, mawk, busybox awk and `gawk --posix`.

## Left to the owner

D1 (where the record lives, `version = 1`, F3), D2 (only deletion releases a table), D3 (repositories updated before MIS-0047) and D4 (wording) are written in NB-0095.
