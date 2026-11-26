# Migrations

Some changes of a standard cannot be expressed by rendering a file again: a file moves, a key of
`codebase.toml` is renamed, a project is renamed. A layer carries these as **migrations**: data,
not code. `codebase update` runs the ones that apply between the old and the new version of each
layer it moves (design/04 section 8).

A migration never runs a command. A layer that contains a `command` step is refused as soon as it
is read, with the error `CBK-0419`, whatever `codebase.toml` says.

## Where they live

```text
layers/base/migrations/
  README.md
  v2.0.0/
    move-support.toml
    set-aliases.toml
```

One file per migration, `migrations/v<X.Y.Z>/<id>.toml`. The directory is the version of the layer
that introduces the change; the `id` is the name of the file without `.toml`. `README.md` directly
under `migrations/` is documentation and is ignored. Any other file is an error.

## The file

```toml
# migrations/v2.0.0/move-support.toml
id = "move-support"
from = ">=1.0.0, <2.0.0"      # optional
phase = "before"              # "before" or "after"

[[step]]
op = "move"
from = ".github/SUPPORT.md"
to = "SUPPORT.md"

[[step]]
op = "toml_set"
file = "codebase.toml"
path = "agents.aliases"
value = ["CLAUDE.md"]
```

| Key | Meaning |
| --- | --- |
| `id` | equal to the file name without `.toml` |
| `from` | optional requirement on the **old** version of the layer: comparators `<`, `<=`, `>`, `>=`, `=` joined by `,`, all of which must hold |
| `phase` | `before`: on the working tree, before the layers are merged into it. `after`: on the merged result |
| `[[step]]` | the steps, run in order; each has an `op` and the keys of that operation |

An unknown key, in the migration or in a step, is an error (`CBK-0400`) that names the file and the
line. It is found when the layer is read (`new`, `add`, `update`, `check`), not when the migration
runs.

## The operations

Paths are relative to the root of the repository and written with `/`. An absolute path, a `..`
segment, a path that has `\` or `:`, a path inside `.git/` and a path inside `.codebase/update/` are
refused when the layer is read.

| `op` | Keys | What it does | When it is a no-op |
| --- | --- | --- | --- |
| `move` | `from`, `to` | moves a file or a directory | `from` is absent |
| `delete` | `path` | deletes a file or a directory | `path` is absent |
| `toml_set` | `file`, `path`, `value` | sets a key of a TOML file, keeping its comments, order and layout | the key already has the value |
| `json_set` | `file`, `path`, `value` | sets a key of a JSON file, keeping its comments and layout | the key already has the value |
| `replace_regex` | `file`, `pattern`, `replacement` | replaces every match of a regular expression in a text file | nothing matches |
| `rename_project` | `from`, `to` | moves the directory of a project and renames its record in `[project]` of `.codebase/answers.toml` | the project is already at `to` |

Details that matter:

- `move` onto a path that holds a **different** file is an error. Onto an identical file it just
  removes the source. A directory moves with everything in it.
- `path` of `toml_set` and `json_set` is a dotted key path (`workspace.lints.clippy.pedantic`);
  tables and objects on the way are created. A key whose name has a dot cannot be written. `value`
  is any TOML value (a string, a number, a boolean, an array, an inline table); a date is refused
  for `json_set`.
- `replace_regex` uses the Rust `regex` syntax. `^` and `$` match at the ends of the file unless
  the pattern starts with `(?m)`. `${name}` and `${1}` in `replacement` insert groups; write `$$`
  for a dollar sign.
- `rename_project` does not edit manifests: a `replace_regex` step does that.

## Every step is idempotent

Applying a migration to its own result changes nothing. That is what lets an update that stopped on
a conflict run again. The steps above are idempotent by construction, with one exception that the
author owns: **a `replace_regex` pattern must not match its own replacement.** Swapping `a-b` for
`b-a` is not idempotent; replacing `old::` by `new::` is. Each operation of the layers ships a
fixture, `before/`, `migration.toml` and `after/`, and the check applies the migration to `after/`
too and requires the same tree.

A step that cannot apply is an error that stops the update before anything is written: a `move`
onto a different file, a `toml_set` into a file that is not TOML, a file that is missing, a
`rename_project` onto an existing directory. The error (`CBK-0420`) names the layer, the file of
the migration and the step.

## Which migrations run

For each layer that changes version, the migrations of the **new** layer whose directory version
`X.Y.Z` satisfies `old < X.Y.Z <= new` and whose `from`, if it has one, matches the old version.
Versions are the `version` of `layer.toml`, compared as semantic versions (`1.10.0` is after
`1.2.0`); a layer that has migrations must therefore use `X.Y.Z` versions.

Order: layers in the order of the shape, then by version, then by `id`; the `before` migrations
first, then the merge, then the `after` migrations.

## What `codebase update` prints

One line per step that changed something, with the other per-path lines, sorted by path:

```text
migrated  .github/SUPPORT.md moved to SUPPORT.md (migration base/2.0.0/move-support)
migrated  codebase.toml set agents.aliases (migration base/2.0.0/set-aliases)
```

A migration whose steps were all no-ops prints nothing. `--dry-run` prints the same lines and the
diff of every migrated file, and writes nothing.

## How a migration meets the merge

The `before` phase edits the working tree in memory, then the merge reads that tree. The `after`
phase edits the merged result. Nothing is written until the whole update is computed, so a step
that cannot apply leaves the repository exactly as it was. A migration does not follow a symbolic
link, so it cannot read or write outside the repository.

There is no special case for managed files. The old render (`O`) is what the old layer generated, at
the old paths. A managed file that a migration moves to the path where the new layer generates it
therefore has no base there: if the moved file equals what the layer generates, nothing happens;
if it differs, the merge reports a conflict at the new path (design/04 section 5.2, "created on both
sides"). Move a managed file in a migration only when the new layer generates the same content.
