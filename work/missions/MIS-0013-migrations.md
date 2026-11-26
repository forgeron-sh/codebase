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

- 2026-11-26 coder: J1 and J2 done on `claude/affectionate-mendel-fmwko1`, status `review`. Report in `work/runs/MIS-0013/report.md`. New codes: `CBK-0419` (a `command` step, refused), `CBK-0420` (a step that cannot apply, or a layer with migrations whose versions are not `X.Y.Z`); format errors are `CBK-0400`. Open question for the owner: a managed file moved by a `before` migration has no base at its new path (finding 1 of the report).
- 2026-11-26, reviewer (`work/runs/MIS-0013/review.md`, round 1, full lane): valid, no blocking finding; every attack held and 8 mutants were killed.
- 2026-11-26, owner, by the orchestrator, taking the most conservative option each time, nothing reopened: (1) a managed file moved by a `before` migration has no merge base at its new path, so it conflicts when its text differs from the layer's; `design/04` section 5.2 is not changed, and the J2 line "with the merged content" is read as "with the content of the layer" (the fixture moves a file whose text does not change). Moving the base along with the file is a later decision. (2) The `after` phase still runs when conflicts remain; whether it should is a notebook item. (3) The symbolic-link guard stays. (4) The root `codebase.lock` and `examples/*/codebase.lock` changed because the required READMEs changed the tree hash.
- 2026-11-26, merge with `main` (MIS-0014 and MIS-0015 already merged): the codes of this mission became `CBK-0425` (`command` step) and `CBK-0426` (a step that cannot apply), because MIS-0015 took `CBK-0419` to `CBK-0424`. The state file of a pending update lists the paths the migrations wrote under `allowed`, so that `--abort` restores them and `--continue` does not take them for outside edits; no test covers an update that is both pending and migrated. 575 tests passed, 7 skipped.
