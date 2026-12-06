# MIS-0013 coder report

Lane `full` (risk T2). Started from `0061a46` on `claude/affectionate-mendel-fmwko1`.

## What I built

- **The format** (`crates/codebase-template/src/migration.rs`). A layer reads `migrations/v<X.Y.Z>/<id>.toml` when it is loaded, so a bad migration is refused whenever the layer is resolved (`new`, `add`, `update`), not when it would run. Unknown keys (top level or in a step) are `CBK-0400` with the file and the line; a key that exists but does not belong to the step's operation is the same error at its line; a `command` step is the new `CBK-0419`; a path that is absolute, has `..`, `.`, `\`, `:`, a control character, an empty segment, or that is inside `.git/` or `.codebase/update/` (compared without case and without the trailing dots and spaces Windows drops) is `CBK-0400`; a pattern that is not a regular expression, a date in a `json_set` value, a move into itself, an `id` that differs from the file name, and a `from` that is not a requirement are refused too. `migrations/README.md` is ignored; any other file under `migrations/` is an error.
- **The edits** (`patch.rs` of the template crate): `set_toml_key`, `set_json_key` (format-preserving, DEC-0048, built on the code `patch` already has) and `replace_text`. Each returns `None` when nothing would change, which is how idempotence is decided.
- **The runner** (`crates/codebase-update/src/migrate.rs`): `Files` (what a migration reads), `Tree` (the working tree in memory over `Files`), `select` and `run`. Selection is `old < X.Y.Z <= new` and `from` matching the old version, versions compared as numbers, layers in the order given, then version, then id. A step that changed nothing is not reported. A step that cannot apply is `CBK-0420` naming the layer, the file of the migration and the step.
- **The command** (`crates/codebase/src/update.rs`): `before` migrations edit the tree in memory, the merge reads that tree, the outcomes go into the tree, `after` migrations run on it, and only then is anything written (`apply` writes the difference with the disk, removals first). The `migrated  <what> (migration <layer>/<version>/<id>)` lines are sorted by path with the others (at one path the outcome comes first). `--dry-run` prints them and the diff of every migrated file. After a `rename_project` the new render, the merge and the bookkeeping use the record as the tree has it, so the answers file and the lock describe the project at its new path.
- **A guard the contract did not list**: `DiskFiles::check` refuses a path that goes through a symbolic link (`CBK-0420`), for reading and writing. Without it a layer could write outside the repository through a link committed in it.
- **Docs**: `docs/migrations.md`; the three `layers/*/migrations/README.md` point to it.

## Milestones and checks

| Line of the mission | Check |
| --- | --- |
| J1: every fixture gives `after/` byte for byte | `crates/codebase-update/tests/migrations.rs` `every_fixture_gives_its_after_tree_byte_for_byte`, over the 18 fixtures of `tests/fixtures/migrations/<op>/<case>/`; each of the six operations has at least one (`cases()` fails otherwise) |
| J1: applying again to `after/` changes nothing | `applying_a_migration_to_its_own_result_changes_nothing` (tree equal and nothing reported); `a_step_that_changes_nothing_is_not_reported_and_one_that_does_is` |
| J1: absolute path, `..`, `.git/` | `a_path_outside_the_repository_is_refused_when_the_layer_is_resolved` (13 paths, and every field that names a path) |
| J1: a `command` step, with its code | `a_command_step_is_refused_with_its_own_code_whatever_it_says` (`CBK-0419`, file and line) |
| J1: an unknown key, with its line | `an_unknown_key_is_an_error_with_its_line` (top level line 3, step line 11, key of another operation line 8) |
| J1: a `move` onto an existing different file | `a_move_onto_an_existing_different_file_cannot_apply` (file, directory with one file in the way, directory in the way, file in the way); `the_other_steps_that_cannot_apply_stop_too`; both check that the tree is unchanged |
| J1: selection 1.0.0 to 2.0.0 | `selection_runs_the_migrations_between_the_versions_in_order` (runs v1.1.0 and v2.0.0, not v1.0.0 or v2.1.0, skips the one whose `from` excludes 1.0.0, 1.10.0 after 1.1.0); `a_layer_that_does_not_change_version_or_goes_back_runs_nothing` |
| J1: order version then id | the same test, and `within_a_phase_the_layers_run_in_the_order_of_the_shape` |
| J2: phases, output, `check` | `crates/codebase/tests/update_migrations.rs` `migrations_run_in_their_phases_and_the_update_checks_out`: exit 0, stdout equals `tests/expect/update/migrations.txt`, the file at its new path equal to a fresh `codebase new` at v2.0.0, the key set, the two migrations that must not run did not, `codebase check` exits 0, a second update says `Up to date` |
| J2: `--dry-run` | `the_dry_run_prints_the_migrated_lines_and_writes_nothing` (same `migrated` lines as the real run, the diff of the move and of the key, snapshot unchanged) |
| J2: a migration that cannot apply | `a_migration_that_cannot_apply_stops_the_update_before_anything_is_written`: exit 1, `CBK-0420`, `migrations/v2.0.0/broken.toml`, step 2, hash of every file and `git status` unchanged, with and without `--dry-run` |
| not in the contract | `a_command_step_is_refused_whatever_the_contract_says` (through `update`), `a_migration_does_not_follow_a_symbolic_link_out_of_the_repository` (Unix only), `a_moved_managed_file_edited_locally_is_a_conflict_at_its_new_path` (pins the finding below) |

## What I decided where the mission left room

- `phase` is required. `from` of a migration needs a comparator (`=1.0.0`, not `1.0.0`).
- `move` with `from` absent is a no-op whether or not `to` exists. `move` onto an identical file removes the source. `delete` takes a file or a directory. `toml_set`, `json_set` and `replace_regex` on a file that does not exist are errors (creating a file nobody asked for seemed worse than stopping).
- The line of a step is `<path> <what>`: `A moved to B`, `P deleted`, `F set a.b`, `F text replaced`, `A renamed to B`, sorted by the path where the step starts (`from`, `path` or `file`).
- `rename_project` takes the project's directory as `from` and `to`, which are the keys of `[project]`. It renames the record and the prefix of the file hashes in it; the answers file is rewritten with the same code that writes it, so its layout is the one `new` and `add` give.
- The `after` phase also runs when the merge left conflicts (the files are written as before, the contract, lock and answers are not moved). A `toml_set` into a file that holds conflict markers then fails and stops the update. The contract did not settle this.
- A layer with migrations must have `X.Y.Z` versions (`CBK-0420` otherwise); a layer without migrations may have any version.
- The `command` step and every other format error are found when the layer is loaded, including the old layer of an update.

## Findings for the owner

1. **A managed file moved by a `before` migration has no base at its new path.** `O` is the old render at the old paths; the move is applied as written (no special case, as the contract says). At the new path `o` is absent, so the file is `Same` when it equals what the layer generates, and a `conflict-add` as soon as it differs, even when the user never edited it and only upstream changed its text. The J2 line "the file is at its new path with the merged content" cannot happen for a renamed managed file; the fixture moves `OLD.md` to `docs/OLD.md`, which v2.0.0 generates with the same text. `a_moved_managed_file_edited_locally_is_a_conflict_at_its_new_path` pins the behaviour and `docs/migrations.md` says it. If renames with changes are wanted, the runner has to move the entry of `O` too (a design change of `design/04` section 5.2); I did not do it.
2. `design/12-roadmap.md` lists MIS-0013 as `T1`; the mission file says `T2`. I followed the mission file.

## What I could not do or that is limited

- Mode bits are not kept by a move (the file is written again): an executable script loses its `x`.
- A symbolic link inside a moved or deleted directory is skipped, so it stays behind; empty directories are not moved. Ignored files (`node_modules`) inside a moved directory are read into memory and moved with it.
- `move` and `delete` on a path through a symbolic link are refused, not followed; the message says what to do.
- No fixture at the command level for `rename_project`, `json_set` or `replace_regex` (the operation fixtures cover them; the command is covered with `move` and `toml_set`).
- Nothing was run on macOS or Windows. The symlink test is Unix only.

## Deviations from the process

- The tests commits compile because the types and the signatures exist with bodies that return an error or nothing; I ran them red before writing the code (13 of 13 failing for J1, 4 of 5 for J2: the `command` check of J2 already passed because the layer refuses the step when it is loaded, which is J1 code).
- `tests/expect/update/migrations.txt` was committed with a line `kept docs/OLD.md (yours, unchanged upstream)` that I had guessed; the command prints nothing for that path (`w = n`, the same change on both sides, is `unchanged`), which is the right behaviour, so I fixed the expected file in the J2 code commit. No assertion was loosened.
- The symlink test and `a_command_step...` through `update` were added with the code, not in the tests commit.
- `codebase.lock` at the root changed (`codebase lock`): the contract of the mission requires new text in `layers/*/migrations/README.md`, which changes the tree hash the root lock pins and made `dogfood` fail. `examples/*/codebase.lock` changed for the same reason (`cargo xtask shop`). Both outside the paths listed in `touches` for the first, as required by the prompt for the second.
- The environment had neither `cargo-nextest` nor `cargo-deny`; I installed `cargo-nextest` 0.9.152 and `cargo-deny` 0.21.0 (0.22 needs rustc 1.95; this repository pins 1.93).

## Final run

`cargo fmt --all`: no output, exit 0. `cargo clippy --workspace --all-targets --locked -- -D warnings`: finished, no warning, exit 0. `cargo nextest run --workspace --locked`: 538 tests run, 538 passed, 7 skipped. The two migrations checks were run five times in a row: 19 of 19 each time.
