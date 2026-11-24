+++
id = "MIS-0013"
title = "Migrations as data and their runner"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0012"]
decided = ["DEC-0014", "DEC-0039", "DEC-0048"]
touches = ["crates/codebase-update/", "crates/codebase-template/", "crates/codebase/", "tests/fixtures/migrations/", "tests/fixtures/update/", "tests/expect/update/", "layers/base/migrations/README.md", "layers/ts/migrations/README.md", "layers/rust/migrations/README.md", "docs/migrations.md"]
risk = "T2"
needs_owner = []
+++

## Objective

A layer can carry migrations, files `migrations/v<X.Y.Z>/<id>.toml` made of data steps (`move`, `delete`, `toml_set`, `json_set`, `replace_regex`, `rename_project`), and `codebase update` runs the ones that apply between the old and the new version of the layer, the `before` phase on the working tree before the merge and the `after` phase after it.

## Why

Some changes of a standard cannot be expressed by re-rendering a file: a file moves, a key of the contract is renamed, a project is renamed. Copier runs shell commands for that, which makes an update a way to run code from the policy repository on every machine. Codebase keeps migrations as data (`design/04` §8). This mission is `T2` for that reason: it writes into users' repositories from a remote source.

## Constraints

- Format as in `design/04` §8: `id` (equal to the file name without `.toml`), `from` (an optional requirement on the old version of the layer, comparators `<`, `<=`, `>`, `>=`, `=` joined by `,`), `phase` (`before` or `after`), `[[step]]` with `op` and its fields. Unknown keys are an error (`CBK-0400`, with the file and line), checked when the layer is resolved, not when the migration runs.
- Operations: `move` (`from`, `to`: a file or a directory), `delete` (`path`), `toml_set` and `json_set` (`file`, `path` as a dotted key path, `value`; format-preserving, DEC-0048), `replace_regex` (`file`, `pattern`, `replacement`; the `regex` crate already pinned; `${name}` groups), `rename_project` (`from`, `to`: moves the project's directory and renames its record in `[project]` of `.codebase/answers.toml`; it does not edit manifests, a `replace_regex` does that).
- Every step is **idempotent**: applying a migration to its own result changes nothing. Concretely: `move` with `from` absent and `to` present is a no-op; `delete` of an absent path is a no-op; `*_set` of a key that already has the value is a no-op; `replace_regex` documents that its pattern must not match its own replacement and a migration whose second run changes the file fails its fixture test. A step that cannot apply (`move` onto an existing different file, `toml_set` into a file that is not TOML, `rename_project` onto an existing directory) is an error that stops the update before anything is written.
- Paths are relative to the repository root, with `/`; an absolute path, a `..` segment, a path under `.git/` or under `.codebase/update/` is refused when the layer is resolved.
- A `command` step (`design/04` §8 `trust = "exec"`) is refused in this initiative with a dedicated `CBK-04xx` error, whatever `codebase.toml` says. Allowing it behind `[trust] exec` is later work, not this mission.
- Selection: for each layer that changes version, the migrations of the **new** layer whose directory version `X.Y.Z` satisfies `old < X.Y.Z <= new` (versions of `layer.toml`, compared as semver) and whose `from`, if any, matches the old version. Order: by version, then by `id`; within one phase, layers in the order of the shape.
- Runner: in memory. `before` migrations apply to `W` before MIS-0011 merges; `after` migrations apply to the merged result. Nothing is written until the whole update is computed, so a failing migration leaves the tree unchanged. A migration step that touches a `managed` file of `N` is applied before the merge for `before` and after it for `after`, as written; no special case.
- `update` prints one line per executed step, `migrated  <what> (migration <layer>/<version>/<id>)`, with the other per-path lines, sorted by path, and `--dry-run` prints them too. A migration whose every step was a no-op prints nothing.
- Each operation has at least one fixture with `before/`, `migration.toml` and `after/` under `tests/fixtures/migrations/<op>/<case>/`.
- User documentation of the format: `docs/migrations.md`; the three `layers/*/migrations/README.md` point to it. The official layers stay at version 1.0.0 and get no migration in this mission.

## Spikes

None (the `regex` crate and the format-preserving editors are already settled).

## Out of scope

`command` steps and `[trust]` (refused, see Constraints). Starlark migrations (`design/04` §8, tier 3). Migrations of `codebase.toml`'s schema (`design/02` §7).

## Context

`design/04` §5.2, §8; DEC-0048; MIS-0009 (versions and the layer reader), MIS-0012 (the command and its output).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the operations and the selection are right | `cargo nextest run -p codebase-update --test migrations`: every fixture under `tests/fixtures/migrations/` gives its `after/` tree byte for byte, and applying it again to `after/` gives `after/`; the refusals: an absolute path, `..`, a path under `.git/`, a `command` step (its code), an unknown key (with its line), a `move` onto an existing different file; selection from 1.0.0 to 2.0.0 runs the migrations of `v1.1.0/` and `v2.0.0/` and not those of `v1.0.0/` or `v2.1.0/`, and skips one whose `from` excludes 1.0.0; the order is version then id |
| J2 | `update` runs migrations in their phases | `cargo nextest run -p codebase --test update_migrations`: the fixture policy's v2.0.0 gets a `before` migration that moves a managed file and an `after` migration that sets a key of `codebase.toml`; `update --to base@v2.0.0 --to kit@v2.0.0 --defaults` exits 0, the file is at its new path with the merged content, the key is set, the standard output equals `tests/expect/update/migrations.txt`, and `codebase check` exits 0; `--dry-run` prints the same `migrated` lines and writes nothing; a v2.0.0 whose migration cannot apply makes `update` exit 1 with the file of the migration in the message, and the hash of every file is unchanged |

## Stop when

A migration of the fixtures cannot be made idempotent with the six operations: record it and ask the owner (it would be a missing operation of `design/04` §8). A design question about the interaction of a migration with the three-way merge comes up that this contract does not settle.

## Log
- 2026-11-24, milestones. The checks were written by hand and committed first (fb160ea): 17 fixtures under `tests/fixtures/migrations/<op>/<case>/` (`before/`, `migration.toml`, `after/`), `crates/codebase-update/tests/migrations.rs` (J1), `crates/codebase/tests/update_migrations.rs` (J2), `tests/fixtures/update/migrations/v2.0.0` (kit moves `tools.toml` to `config/tools.toml` in a `before` migration, base sets `agents.instructions` in an `after` one), `tests/fixtures/update/migrations-fail/` (a `move` onto a different file) and `tests/expect/update/migrations.txt`, computed by hand. The code came after (55a710f). J1 and J2 pass on Linux with no change to an assertion.
- Honest deviations from my own frozen files, no assertion weakened. (1) The J1 test requires at least 19 fixtures but I had written 17 (a miscount). I did not edit the test: I added two fixtures (`replace_regex/no-match`, `json_set/deep-existing`) so the check holds as written. (2) `cargo fmt` re-wrapped lines of the two test files, layout only. (3) The failure fixture was first put one directory too deep; it was moved to `tests/fixtures/update/migrations-fail/`, the test is unchanged.
- Where the code is. `codebase-template`: `migration.rs` (format, `Version`, `Requirement`, checked in `Layer::load`, so a bad migration is refused when the layer is resolved), `edit.rs` (`toml_set`, `json_set`, `replace_regex`; format-preserving, DEC-0048). `codebase-update`: `migrate.rs` (`select`, `Workspace`, `run_migrations`). `codebase`: `update.rs` runs the `before` steps on a view of the working tree, merges, folds the outcomes in, runs the `after` steps, prints, and only then writes. Docs: `docs/migrations.md`, the three layer READMEs. `codebase.lock` and `examples/` regenerated (the READMEs changed the layer hashes).
- New codes: `CBK-0419` a `command` step (refused whatever `codebase.toml` says); `CBK-0420` a step that cannot apply (exit 1, the update stops before anything is written). Format errors (unknown key with its line, bad path, bad `from`) are `CBK-0400`.
- Interpretations, for the owner to confirm. (1) Line format: `migrated  <op> <paths> (migration <layer>/<version>/<id>)`, for example `migrated  move tools.toml to config/tools.toml (migration kit/2.0.0/move-tools)`; sorted by the first path of the step, after the merge line of the same path. (2) A `toml_set`, `json_set` or `replace_regex` on a missing file is an error; `move`, `delete` and `rename_project` of something absent are no-ops. (3) `rename_project` also renames the paths of the project's recorded files; in the `before` phase it moves what the new render sees, in `after` only the record. (4) Interaction with the merge, as the contract says, no special case: a file moved by a `before` migration is, for the merge, a file with no base at its new path. A `patch` file merges by key (the J2 fixture), but a `managed` file moved and also changed upstream is a `conflict-add` unless it equals the new render. Not covered by a check; to decide later if it hurts. (5) A layer whose `version` is not `X.Y.Z` and that has migrations is an error at update time.
- Battery on Linux: `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `env -u CODEBASE_REQUIRE_DELEGATE_TOOLS cargo nextest run --workspace` (534 passed, 7 skipped), `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `check --strict` (0 errors, 0 warnings, 1 info as before), `rules test` (22 rules, 0 failed).
- CI of the pull request #17 (head e666d98) ran green on Linux, macOS and Windows: the whole workspace test run, so J1 (19 fixtures, the refusals, the selection) and J2 (both phases, the dry run, the failing migration) pass on the three systems with the same output, `/` in paths and LF. Still UNVERIFIED: the dependency-cruiser and gitleaks tests locally (CI runs the real tools); `rename_project` and `delete` of a directory only through the fixtures, not through `update`; a migration on a `managed` file that is moved and also changed upstream (see interpretation 4); `gh:` layers.
