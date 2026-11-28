# The task plan: `codebase plan`

`codebase plan <target>... [--format text|json]` prints the tasks that the targets need, each once, in an order where a task comes after every task it needs (`design/06` sections 2 and 3). It runs nothing, hashes nothing and writes nothing: running the plan is `codebase run` (MIS-0026). The plan is computed by the crate `codebase-plan`, which does no I/O.

It reads the repository as `codebase check` does: `codebase.toml` with the contract fragments of the layers of `extends` merged under it (`codebase.lock` must pin them), and the workspace model of the files git tracks (`codebase workspace`).

## Resolved tasks

A task of `[tasks.<name>]` with a `for` selector is given to every project the selector matches (`kind:`, `lang:`, `tag:`, `path:`, an alias, `*`, combined with `&`, `|`, `!`, the selectors of the rules). A `[tasks.<name>]` without `for` is given to no project: only a `[project."x".tasks.<name>]` of its own reaches it, and that table then stands alone.

A `[project."x".tasks.<name>]` applies to the projects its key names (a project path, a glob of paths, or an alias). Over the task a project inherits, field by field:

| Field | Override |
| --- | --- |
| `run`, `script`, `timeout`, `retries`, `network`, `persistent`, `ready_when`, `cache` | replaced; setting `run` clears an inherited `script`, and the reverse |
| `inputs` | added after the inherited ones; a first entry `"!replace"` drops the inherited ones (and is dropped itself) |
| `outputs`, `needs`, `protected`, `env`, `resources` | replaced whole |

For a project the selector did not match, the table defines a task for that project alone.

When a layer and the repository both write the same `[project."x".tasks.<name>]`, one with `run` and the other with `script`, the text merged last (the repository, after the layers in the order of `extends`) sets the command and clears the other, as it sets any scalar. In `[tasks.<name>]` itself the two are not resolved: a `run` from one text and a `script` from another is CBK-0523.

A resolved task has: its id `<project>#<name>`, its command (`run` or `script`, the text as written: it is not parsed, and `{{ ... }}` is not evaluated), `cwd` (the project's directory), `inputs` and `outputs` (as written, not expanded), `needs` (as task ids), `env` (the task's additions over `[env]`), `timeout`, `retries`, `network`, `protected`, `resources`, `persistent`, `ready_when` and `cache` as the contract states them (no default is filled in), `defined` (the tables that define it) and `provenance`: for each field a contract states, the file, the layer when it comes from one, and the line. A scalar has the one place that set it; a list or a table has every place that added to it.

## `needs` and targets

| Entry | Meaning |
| --- | --- |
| `name` | in `needs`, the task `name` of the same project; as a target, the task `name` of every project that has it |
| `project#name` | the task of one project, named by its path or an alias |
| `selector#name` | the task of every project the selector matches that has it; the others are skipped |
| `^name` | `needs` only: the task `name` of each direct dependency project (the project edges of the model: manifests and `depends_on`), skipped where it is absent; one level, the rest follows from their own `needs` |

The plan is the closure of the targets over `needs`, duplicates merged, ordered so that a task comes after every task it needs; among tasks that can come next, the first by project then name. The order is the same on every system.

A task that needs itself, or tasks that need each other through any of these entries, are a cycle: it is refused, with one line per task, the entry that makes it need the next and where that entry is written. The other problems are reported together with it, every one, not only the first.

## Output

`--format text` (the default) is one line per task, in order, with what it needs:

```text
packages/core#build
packages/lib#build  needs packages/core#build
apps/app#test  needs apps/app#build, packages/lib#build
```

`--format json` is `codebase-plan/1`, whose JSON Schema is `schema/codebase-plan-1.json`: `schema`, `targets` (as given), `tasks` (in order, each with the fields above) and `edges` (`from` needs `to`, sorted by the position of `from`, then of `to`). Errors go to stderr in either format.

| Exit | Meaning |
| --- | --- |
| 0 | the plan was printed |
| 1 | a plan error below, or a manifest that cannot be read |
| 2 | `codebase.toml` or a layer of `extends` is invalid or cannot be read |
| 4 | the environment: no `git`, not a repository, no clock |

## Error codes

Each error has a code, what, why, fix, a docs link and, when there is one, where (DEC-0039).

- CBK-0517: a `needs` entry names a task that the project it points at does not have (`name`, `project#name`), or that no project of its selector has (`selector#name`).
- CBK-0518: a `needs` entry or a target `project#name` names a project that does not exist: a plain path that is no project's path or alias.
- CBK-0519: the selector of a `needs` entry or of a target, `selector#name`, matches no project.
- CBK-0520: a `needs` entry, a target or a `for` selector cannot be read: an empty name, a `#` with nothing on one side, `^` in a target, a selector that does not parse.
- CBK-0521: tasks need each other in a cycle, or a task needs itself; the path of the cycle is printed with the place of each entry.
- CBK-0522: a target selects no task; the message lists the task names of the repository.
- CBK-0523: a resolved task has neither `run` nor `script`, or has both because, in `[tasks.<name>]` (not in an override), a layer sets one and the repository or another layer the other.
- CBK-0524: a `[project."x".tasks.<name>]` whose key names no project.
- CBK-0525: two `[project."x".tasks.<name>]` tables (a glob and a path, say) apply to the same task of one project.
- CBK-0526: a `[project."x".tasks.<name>]` has a `for`, which belongs to `[tasks.<name>]`.

## Limits

Inputs and outputs are carried as text: globs are not expanded, `^:outputs` and `@file:` sets are not resolved. `persistent` and `ready_when` are carried, not acted on. There is no toolchain identity, no key and no cache in the plan. `--affected` and workflows are not part of it.

When a layer and the repository state the same list, the merge of the layers (`design/02` section 6) drops the entries of both that start with `!`: an exclusion such as `"!src/gen/**"` in `inputs` is then lost. The `"!replace"` of an override is read from the text where it is written, so it applies all the same.

`"!replace"` is a marker only as the first entry of an override's `inputs`. Anywhere else (a later entry, a second `"!replace"` after the first, the `inputs` of `[tasks.<name>]`) it is kept as a literal input, carried as text like any other.

In the text output and in the errors, every control character of a name, an id or an entry (ESC, BEL, a newline...) is written `\u{..}`; the JSON escapes them as JSON does.
