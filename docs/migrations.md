# Migrations

Some changes of a standard cannot be expressed by rendering a file again: a file moves, a key of the contract is renamed, a project is renamed. A layer carries these changes as **migrations**: data, not code. `codebase update` runs the ones that apply between the old and the new version of the layer.

Nothing in a migration runs a command. A layer from a policy repository cannot run code on your machine through an update (`design/04` section 8).

## Where they are

```text
layers/base/
  layer.toml                       version = "3.3.0"
  migrations/
    v3.3.0/
      move-support.toml
```

A migration is `migrations/v<X.Y.Z>/<id>.toml`. The directory is the version of the layer that introduces the change. The `id` is the file name without `.toml`.

## The file

```toml
id = "move-support"
from = "<3.3.0"        # optional: which old versions of the layer it applies to
phase = "before"       # "before" or "after"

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

- `id` must equal the file name.
- `from` is a requirement on the **old** version of the layer: comparators `<`, `<=`, `>`, `>=`, `=` joined by `,` (`">=1.0.0, <2.0.0"`). Without it, every old version matches.
- `phase`: `before` runs on your working tree before the merge of the new files, `after` runs on the merged result.
- Every key is checked when the layer is read, not when the migration runs. An unknown key is `CBK-0400` and names the file and the line.

## The operations

| `op` | Fields | What it does |
| --- | --- | --- |
| `move` | `from`, `to` | Moves a file or a directory. |
| `delete` | `path` | Deletes a file or a directory. |
| `toml_set` | `file`, `path`, `value` | Sets a key of a TOML file. `path` is a dotted key path. Comments, order and layout of the rest of the file are kept. |
| `json_set` | `file`, `path`, `value` | The same for a JSON file. |
| `replace_regex` | `file`, `pattern`, `replacement` | Replaces every match of a regular expression (the `regex` crate syntax). `${name}` and `$1` name groups in `replacement`. |
| `rename_project` | `from`, `to` | Moves the directory of a project that `codebase add` created and renames its record in `[project]` of `.codebase/answers.toml` (and the paths of its recorded files). It does not edit manifests: a `replace_regex` does that. Use it in a `before` migration, so that the new files are rendered at the new path. |

A `value` is written inline: `"text"`, `3`, `true`, `["a", "b"]`, `{ a = 1 }`. For `json_set` it must have a JSON form (no date).

### Paths

A path is relative to the repository root and written with `/`. An absolute path, a `..` segment, a drive letter, a backslash, a path under `.git/` or under `.codebase/update/` is refused when the layer is read.

### Every step is idempotent

Applying a migration to its own result changes nothing:

- `move`: with `from` absent, nothing happens, whether `to` exists or not. If `to` exists with the same content the file is just removed from `from`. If `to` exists with other content, the step cannot apply.
- `delete` of an absent path does nothing.
- `toml_set` and `json_set` of a key that already has the value do nothing. The file must exist and be valid TOML or JSON.
- `replace_regex`: **the pattern must not match its own replacement**, or the second run changes the file again. The fixture of the operation fails if it does. A file that does not exist cannot be edited.
- `rename_project` of a project that is not there (or was renamed already) does nothing.

A step that cannot apply (`move` onto a different file, `toml_set` into a file that is not TOML, `rename_project` onto an existing directory) is the error `CBK-0420`. It names the migration file, the layer and the step, and **the update stops before anything is written**.

## How `codebase update` runs them

For each layer whose version goes up, the migrations of its **new** version are chosen when:

- the version of their directory is above the old version of the layer and not above its new version (`old < X.Y.Z <= new`, compared as semantic versions: `1.10.0` is above `1.2.0`), and
- their `from`, if any, matches the old version.

Order: by version, then by `id`; for one phase, the layers in the order of the shape.

The update works in memory. The `before` migrations change a copy of your working tree, then the new files are merged into it (three-way, by ownership), then the `after` migrations change the merged result. Only when everything is computed are the files written, so a migration that fails leaves the repository as it was. A step on a file that the layers also render is applied before the merge for `before` and after it for `after`, as written, with no special case: a file moved by a `before` migration is, for the merge, a file that did not exist at the new path in the old version.

`update` prints one line per step that changed something, with the other per-path lines, sorted by path (`--dry-run` prints them too and writes nothing):

```text
migrated  move .github/SUPPORT.md to SUPPORT.md (migration base/3.3.0/move-support)
```

A migration whose steps all did nothing prints nothing.

## Writing one

1. Make the change in the layer's `files/` and raise `version` in `layer.toml`.
2. Add `migrations/v<that version>/<id>.toml`.
3. Add a fixture per operation under `tests/fixtures/migrations/<op>/<case>/`: `before/`, `migration.toml`, `after/`. `cargo nextest run -p codebase-update --test migrations` applies the migration to `before/`, expects `after/` byte for byte, then applies it again to `after/` and expects no change.

Not available in this version: `command` steps (refused with `CBK-0419`, whatever `codebase.toml` says), Starlark migrations, migrations of the schema of `codebase.toml`.
