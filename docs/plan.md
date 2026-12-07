# The task plan: `codebase plan`

`codebase plan <target>... [--affected --base <rev>] [--format text|json]` prints the tasks that the targets need, each once, in an order where a task comes after every task it needs (`design/06` sections 2 and 3). It runs nothing, hashes nothing and writes nothing: running the plan is `codebase run` (MIS-0026). The plan is computed by the crate `codebase-plan`, which does no I/O.

It reads the repository as `codebase check` does: `codebase.toml` with the contract fragments of the layers of `extends` merged under it (`codebase.lock` must pin them), and the workspace model of the files git tracks (`codebase workspace`).

## Resolved tasks

A task of `[tasks.<name>]` with a `for` selector is given to every project the selector matches (`kind:`, `lang:`, `tag:`, `path:`, an alias, `*`, combined with `&`, `|`, `!`, the selectors of the rules). A `[tasks.<name>]` without `for` is given to no project: only a `[project."x".tasks.<name>]` of its own reaches it, and that table then stands alone.

A `[project."x".tasks.<name>]` applies to the projects its key names (a project path, a glob of paths, or an alias). Over the task a project inherits, field by field:

| Field | Override |
| --- | --- |
| `run`, `script`, `timeout`, `retries`, `network`, `persistent`, `interactive`, `cache` | replaced; setting `run` clears an inherited `script`, and the reverse |
| `inputs` | added after the inherited ones; a first entry `"!replace"` drops the inherited ones (and is dropped itself) |
| `outputs`, `reports`, `needs`, `protected`, `env`, `resources`, `ready_when` | replaced whole |

For a project the selector did not match, the table defines a task for that project alone.

When a layer and the repository both write the same `[project."x".tasks.<name>]`, one with `run` and the other with `script`, the text merged last (the repository, after the layers in the order of `extends`) sets the command and clears the other, as it sets any scalar. In `[tasks.<name>]` itself the two are not resolved: a `run` from one text and a `script` from another is CBK-0523.

A resolved task has: its id `<project>#<name>`, its command (`run` or `script`, the text as written: it is not parsed, and `{{ ... }}` is not evaluated), `cwd` (the project's directory), `inputs` and `outputs` (as written, not expanded), `needs` (as task ids), `env` (the task's additions over `[env]`), `timeout`, `retries`, `network`, `protected`, `resources`, `persistent`, `ready_when`, `interactive` and `cache` as the contract states them (no default is filled in), `defined` (the tables that define it) and `provenance`: for each field a contract states, the file, the layer when it comes from one, and the line. A scalar has the one place that set it; a list or a table has every place that added to it.

A task with `reports = ["junit:<glob>", ...]` (MIS-0041; the JUnit reports `codebase run` reads after each attempt, `docs/run.md`) has them in the plan as written, resolved and overridden as `outputs` is, with their provenance; a task without `reports` has no `reports` field, so the plan of a contract that writes none is unchanged.

A task may also be made by an engine (MIS-0098, `docs/capabilities.md`, "An engine as a task"): a capability a kind requires, whose engine has a `check` table over the project, is the task `<project>#<capability>`, unless the contract writes a task of that name. It has `defined` and `provenance` of the engine file and its layer, and in the JSON an `engine` object (the capability, the engine, the mode, the tool, the parser and its options, the digests of the engine file and of the settings, and, for an engine with a renderer, the `config`: renderer, path and digest of the rendered file); a task no engine made has no `engine` field. A task that cannot be made says CBK-0660, CBK-0662, CBK-0663 or CBK-0665 to CBK-0668 (`docs/capabilities.md`). A plan writes no config: `codebase run` does.

## Long-running tasks: `persistent`, `ready_when`, `interactive`

DEC-0080 gives three fields to a task that does not end by itself or that takes the terminal. This version reads, merges and checks them, and `codebase run` acts on them (`docs/run.md`, "Long-running tasks").

- `persistent = true`: the task is a service. It is never cached, has no `retries` and no `timeout`.
- `ready_when`: a table, only on a persistent task, that says when the service is ready. `port` is a TCP port from 1 to 65535, `log` a non-empty text that appears in a line of the task's output (a literal substring), `http` an `http://` URL with a host and no user information (no TLS), `timeout` a duration of at most `1h` (`60s` when absent). At least one of `port`, `log` and `http`. The string `ready_when = "listening"` of earlier versions never did anything and is now a contract error that names the table form (CBK-0108). A table of `[tasks.<name>]` written by a layer and by the repository is merged by key (DEC-0016, as `resources`); a `[project."x".tasks.<name>]` replaces it whole.
- `interactive = true`: the task owns the terminal. A boolean, replaced like the other scalars; the plan shows it as written and fills no default. `codebase run` gives such a task the terminal's standard input, output and error, runs it alone and never caches it (`docs/run.md`, "Interactive tasks"); more than one selected in one run is an error of `run`, not of the plan (CBK-0690, `docs/run.md`), since the plan does not know which tasks a run selects.

The shape of `ready_when` (no probe, a port or a timeout out of range, an empty `log`, a bad `http`) is checked by the contract crate where the text is read (CBK-0108, with the line), and again by the plan on the merged tasks (CBK-0681). The rules between tasks are plan errors, exit 1, found for every task of the plan that is built, not only for the selected ones, once each `needs` entry is resolved (a `^name` or a `selector#name` is checked for every task it reaches); CBK-0680 to CBK-0684 are described below.

## `needs` and targets

| Entry | Meaning |
| --- | --- |
| `name` | in `needs`, the task `name` of the same project; as a target, the task `name` of every project that has it |
| `project#name` | the task of one project, named by its path or an alias |
| `selector#name` | the task of every project the selector matches that has it; the others are skipped |
| `^name` | `needs` only: the task `name` of each direct dependency project (the project edges of the model: manifests and `depends_on`), skipped where it is absent; one level, the rest follows from their own `needs` |

The plan is the closure of the targets over `needs`, duplicates merged, ordered so that a task comes after every task it needs; among tasks that can come next, the first by project then name. The order is the same on every system.

A task that needs itself, or tasks that need each other through any of these entries, are a cycle: it is refused, with one line per task, the entry that makes it need the next and where that entry is written. The other problems are reported together with it, every one, not only the first.

## Workflows

A workflow is a named list of steps (`design/02`, MIS-0033):

```toml
[workflows.check]
steps = ["codebase:check", "lint", "app#test", "tag:ui#build"]
```

A target that is the name of a workflow stands for its steps. Each step is a target as above (`name`, `project#name`, `selector#name`), or a built-in step, or a table of targets ("Steps as tables", below). The plan of a workflow is the union of the tasks its steps select, each once, closed over `needs` and ordered as for any list of targets: there is no order between the steps beyond the `needs` of their tasks and, for a step written as a table, the `needs` between steps below; a step that comes first in the list does not run first. Several targets may mix workflows and tasks (`codebase plan check build`): the union again. A workflow that is not among the targets is not planned, and its steps are not resolved.

The built-in step `codebase:check` is the repository's own `codebase check`, run by `codebase run` as a task with no project, with the environment `codebase run` received (`docs/run.md`). It needs nothing and nothing needs it. It is a step of a workflow only (a string, or one of the `targets` of a table): as a target on the command line it is a task name like any other, which no project has. `codebase:check` is the only built-in, and a step with a `matrix` cannot name it (CBK-0554).

A step that selects nothing (a task no project has, a project that does not exist, a selector that matches no project) is the error that target gives (CBK-0517 to CBK-0522), its message starting with the workflow and the step's 1-based position (``workflow `check`, step 2 (`nothing`): target `nothing` selects no task: ...``), and pointing at the line of the step. A step written twice points at each of its two entries, not twice at the first; across the layers of `extends`, each step of the merged workflow points at the entry of the text it comes from, by the merge's own rule (the first text that lists steps gives them as written, a later text adds only the steps not listed yet: with one layer `["all", "all"]` and a later one `["x", "all"]`, both `all` point at the first layer; MIS-0036). Every failing step is reported, however many there are (each line is found once per workflow, not by a search per step: MIS-0035).

CBK-0539: a problem a workflow shows in the contract itself, an error of the contract (`codebase check` reports it too, exit 2): a workflow with no steps; a workflow whose name is the name of a task, of `[tasks.<name>]` or of a `[project."x".tasks.<name>]` (no shadowing: a target would not say which it means); a step that names a workflow, itself included (no nesting); a step that starts with `codebase:` and is no built-in (the message lists the built-ins). The code is a code of the contract (`codebase_contract::codes::WORKFLOW`), the first free number after CBK-0538. A problem that appears only once the layers of `extends` are merged with the repository's contract (a workflow of one, a task of the same name in the other) is found when the contract is loaded, after the merge, by the same function as the plan (`codebase_plan::workflow_errors`): `codebase check`, `codebase commit-msg`, `codebase plan`, `codebase run`, and the commands of the tools (`tool add`, `tool outdated`, `setup`, `exec`, `doctor`, since MIS-0036; `docs/cli.md`) report it with the same code, the text and line of the workflow or step (a layer's fragment names its layer), and exit 2 (MIS-0035; before, `codebase check` passed and `codebase plan` and `codebase run` exited 1).

### Steps as tables, `needs` and gates

A step is a string, as above, or a table (MIS-0050, DEC-0057). The two forms mix in one array, or a list of tables is written as an array of tables; the inline table may span several lines (the pinned `toml` reads TOML 1.1):

```toml
[workflows.check]
steps = [
  "codebase:check",
  { id = "fmt" },
  { id = "clippy", targets = ["clippy"] },
  { id = "unit", targets = ["lib#test", "app#test"], needs = ["fmt"] },
  { id = "done", targets = [], needs = ["codebase:check", "fmt", "clippy", "unit"] },
]

[[workflows.ci.steps]]
id = "fmt"

[[workflows.ci.steps]]
id = "done"
targets = []
needs = ["fmt"]
```

A table has `id`, `targets`, `needs`, `matrix` and `when`, and no other key (`matrix` and `when`: "`matrix` and `when`: instances of a step", below):

- `id`: 1 to 64 characters, ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit. A string step's id is its text (`"fmt"`, `"app#test"`, `"codebase:check"`), so `needs = ["codebase:check"]` names that step.
- `targets`: the targets of the step, each read as above (`name`, `project#name`, `selector#name`, `codebase:check`). Absent means `[id]`. `targets = []` makes the step a **gate**: it has no task and no process, and must have `needs`.
- `needs`: the ids of steps of the same workflow. No task of the step starts before every step it needs has ended and **succeeded**: the position in the list orders nothing, and a workflow of strings (which has no `needs`) plans and runs exactly as before.

A step's tasks are the tasks its targets select. The tasks they need through the tasks' `needs` are planned and run, and belong to the step only when its targets select them (a task that no step selects runs whenever its own `needs` allow). A task that two steps select is one task of the plan, in both. The plan holds each step as a node with no process: a task of step S waits for the steps S needs, and a step ends when its tasks have; no edge from every task of a step to every task of the next is drawn, so a plan of 10 steps of 200 tasks each costs the tasks and the steps (`edges` holds only the `needs` of tasks).

Across the layers of `extends`, the steps of a workflow are merged by id, in the order of first appearance: a later text's table with an id already listed replaces that step whole, where it stands (a table is not merged key by key); a string already listed is a no-op; an entry `"!x"` removes the string `x`, and only a string: it does not remove a step written as a table with the id `x`, which a later table of that id replaces instead. The problems that depend on the whole workflow (CBK-0568, CBK-0570, a workflow with no steps, and the names and targets of CBK-0539) are looked for in the merged contract, not in a text that has `extends`: such a text may name a step that only its layer defines. Each step keeps the line of the entry it comes from, in `origin`. A problem that only the merge shows (a repository's table whose `needs` close a cycle with a layer's) is found after the merge.

A cycle among the `needs` of steps is a contract problem (CBK-0570, below). A cycle through tasks and steps together, such as a task of step S that needs a task of step T while T needs S, is a plan error, CBK-0521, exit 1: one line per task or step, `task needs step` or `step needs task` for the entry that makes it wait for the next (`needs = ["s1"] of step ci/s2` for a step's `needs`), and where it is written.

The plan's `steps` array and its text lines are present only when a target is a workflow with at least one table step or one `needs`; a workflow of strings has none, and neither does a plan of other targets, so every plan of today is byte for byte the same. The checks of a workflow of strings (`codebase run --report-md`, `--checks github`) are read from the plan's own selection, the `workflow_steps` of its tasks, by `codebase_plan::string_steps`, and are not part of the plan (MIS-0060). The steps come each after the steps it needs, ties by position, one workflow after the other in the order of the targets. Each step has `workflow`, `id`, `position` (from 1, in the workflow), `targets` (as written; none for a gate), `needs`, `gate`, `tasks` (ids; the built-in `codebase:check` first, then the tasks in the order of the plan), `not_affected` (only when true) and `origin`. The text form puts one line per step before the built-in steps and the tasks, `step <workflow>/<id>  needs <ids>  <n> tasks`, or `gate <workflow>/<id>  needs <ids>  0 tasks`, followed by `  not affected` when it is:

```text
step check/fmt  2 tasks
step check/unit  needs fmt  1 task
gate check/done  needs fmt, unit  0 tasks
```

With `--affected`, the filter applies to tasks as before. A step left with no task is kept in the plan, `not_affected` (it will be skipped, and counts as passed for the steps that need it); a gate is never `not_affected`. `codebase:check` is kept when at least one path changed.

Seven problems of the steps are shown by a contract alone. Each is a contract error of `codebase check` and of every command that loads the contract (exit 2), at the line of the step, with its own code (`codebase_contract::codes::STEPS`, the first free numbers after CBK-0565; CBK-0580 to CBK-0599 are kept for observe) and the what, why and fix of DEC-0039. The targets of a table are checked as those of a string step (CBK-0539, then CBK-0517 to CBK-0522 in the plan).

CBK-0566: the `id` of a table is not valid (1 to 64 characters of ASCII letters, digits, `-`, `_` and `.`, starting with a letter or a digit).

CBK-0567: two steps of a workflow have one id: two tables, or a table and a string whose text is that id (a string written twice is one step).

CBK-0568: a `needs` entry names no step of the workflow; the fix lists the ids.

CBK-0569: a step needs itself.

CBK-0570: steps need each other in a cycle: one error for each step of the cycle, each at its own line, saying which step it needs and the whole cycle.

CBK-0571: a gate (`targets = []`) has no `needs`: it would pass whatever happens.

CBK-0572: an empty string among the `targets` of a step.

Not supported: conditions on the outcome of another step, `continue-on-error`, outputs passed between steps, nested workflows. Other built-ins (`codebase:lock`, `codebase:check --delegates`) are not either.

### `matrix` and `when`: instances of a step

A table step may have a `matrix` and a `when` (MIS-0051, DEC-0058). The plan expands a step with a `matrix` into **instances**, evaluates the `when` of each instance, and shows the result; nothing reads the machine but the values the binary gives (below), so the same contract and the same values give the same plan.

```toml
[workflows.ci]
steps = [
  { id = "unit", targets = ["test"], matrix = { project = "kind:crate" } },
  { id = "build", targets = ["a#build"], matrix = { platform = ["linux-x64-gnu", "darwin-arm64"] } },
  { id = "e2e", targets = ["app#e2e"], matrix = { browser = ["chrome", "firefox"] }, when = "git.branch == 'main' && affected" },
  { id = "done", targets = [], needs = ["unit", "build", "e2e"] },
]
```

`matrix` is a table of at most 4 **axes**, not on a gate (CBK-0577). An axis name is 1 to 32 characters of lowercase ASCII letters, digits and `_`, starting with a letter; a name that is not valid, no axis, or more than 4 is CBK-0573. The axes are:

- `project`: a project selector, a string (CBK-0575 when it is not one). One instance for each project the selector matches in which the targets of the step select a task. A selector that leaves no instance is a plan error, CBK-0706.
- `platform`: a list of platform ids (`linux-x64-gnu`, `darwin-arm64`, ...; CBK-0576 for an id that is none). One instance for each. An alias of either libc that `--platform` accepts, `linux-x64` or `linux-arm64`, matches the run's platform of that system and architecture whatever its libc (`linux-x64` runs on `linux-x64-gnu` and `linux-x64-musl`), and the plan shows it as written (MIS-0060). The instances for a platform other than the run's (`--platform <id>`, the machine's by default) stay in the plan, with no task and `reason` `platform`: they are skipped, and count as passed (DEC-0057 6).
- any other axis: a list of 1 to 64 distinct strings, each 1 to 64 characters of ASCII letters, digits, `.`, `_`, `-` and `/` (CBK-0574 for none, a duplicate, a value that is not valid, more than 64, or a value that is not a string).

The instances are the product of the axes, the axes in name order (the first varies slowest), the values in the order written. The id of an instance is the id of the step and its values in that order: `unit (a)`, `build (linux-x64-gnu)`, `e2e (chrome)`, `unit (a, x86)`. `needs` and the gates read the id of the step: `needs = ["unit"]` waits for every instance of `unit`. A step with a `when` and no `matrix` has one instance, with the id of the step. A product over 256 is a plan error before anything is expanded, CBK-0705, exit 1: a plan of 4 axes of 64 values fails at once.

An axis that is neither `project` nor `platform` makes **task instances**: each task the instance's targets select is planned once for each such value, with the id `<project>#<task>[<axis>=<value>,...]` (the axes of the task in name order, `project` and `platform` left out), and `matrix` in the plan JSON of the task. A task instance is the task it is an instance of, with its own id: it has the same command, `needs`, inputs and `env`, and needs the same tasks. The tasks it needs are **not** multiplied: `a#gen` needed by `a#test[target=x86]` and `a#test[target=arm]` is planned once. With `--affected`, a task instance has the reasons of the task, unchanged. `codebase run` sets `CODEBASE_MATRIX_<AXIS>=<value>` (the axis name in capitals) in the environment of every process of a task instance, after every other source (`[env]`, the task's `env`, the files, the `NAME=value` words of a `run`), and no other `CODEBASE_MATRIX_*` variable reaches a task: those of Codebase's own environment are dropped, `codebase exec --strict` does not pass them, and a `pass` does not take them.

`when` is a CEL expression (the engine of the rules, with its budget of 200 000 iterations and a deadline), evaluated once for each instance before any task starts, and it must give a bool. It sees (API 1):

| Name | Value |
| --- | --- |
| `env` | a map of the variables named in `pass` or `hashed` of `[env]` that are set in Codebase's environment. A declared name that is not set is absent: `has(env.NAME)` is false and `env.NAME` is an error (CBK-0362) |
| `ci` | `CI` is set and is neither empty, `false` nor `0` |
| `git` | `git.branch` (`HEAD`'s branch without `refs/heads/`, empty when `HEAD` is detached) and `git.sha` (the commit of `HEAD`, empty before the first commit) |
| `platform` | `platform.id`, `platform.os` and `platform.arch` of the run's platform |
| `workflow` | the name of the workflow |
| `matrix` | the values of the axes of the instance, by axis name (`project` and `platform` included) |
| `affected` | with `--affected`, whether a task the instance selects is affected; true without it |

Any other name is an error. A false `when` skips the instance before any task starts: no task of it is planned for it (a task another instance selects stays), `reason` is `when`, and it counts as passed for the steps that need it, as a step with no affected task does. A result that is not a bool (CBK-0363), an error of evaluation (CBK-0362) or a budget or deadline that is exceeded (CBK-0364) is a problem of the contract, exit 2, never a false.

A `when` is refused before it is parsed when it is longer than 8192 bytes (`codebase_rules::MAX_EXPR_BYTES`) or nests more than 32 levels deep (`codebase_rules::MAX_EXPR_DEPTH`). The depth of a place of the text is the number of brackets open there (parentheses, brackets, braces) plus the weight of the current term of each: one for each link of a chain of field reads, calls and indexes (`a.map(...).map(...)` counts one per call), one for each arithmetic or comparison operator and for each prefix `!` or `-` of a chain of them, one for each ternary open in the bracket (the rest of `a ? b : c ? d : e` is inside the first), and, for each bracket closed in the term, one plus the heaviest term it held; `&&`, `||`, `:` and `,` start a new term (`,` also ends the ternaries open). The parse runs on a thread whose stack is a constant of `codebase-rules` (`PARSE_STACK_BYTES`, 32 MiB, four times what a text at the bounds needs in a debug build), so that the bounds hold on every system; a thread that cannot start is a syntax error of the contract, not a panic. A newline in the engine's message (a regex error has several lines) is printed `\n`, not `\u{a}`. It is CBK-0578, whose message names the bound and its value (MIS-0060). The bounds are what keep an expression from ending the process: the parser and the evaluator recurse at most once per level, and the deadline of one evaluation does not bound one allocation, since a copy of a string or a list is not interrupted. Counting what a closed bracket held bounds what one term can build: a chain of `map` calls that doubles a string with `+` stops at 9 calls (512 times its first size; 34 of them would ask for 16 GiB), and no spread of `+` over the calls of a chain multiplies a value more than about 7,000 times. The same bounds hold for the expressions of the rules (`docs/cli.md`).

The `when` of a plan are bounded in total too (MIS-0060). The first instance of a step whose `when` cannot be evaluated stops that step: its other instances are not evaluated, so a step gives one error, not one per instance. All the `when` evaluations of one plan share a total deadline of 10 s (`codebase_rules::when::PLAN_DEADLINE`), and each evaluation stops at it as well as at its own deadline of 2 s: past it the plan stops with CBK-0364, naming the step and the instance it was evaluating, and no other `when` is evaluated.

A `when` is checked without running anything where the contract is read: a text that is not CEL (CBK-0578), and a name of `env` that `[env]` does not declare in `pass` or `hashed`, written `env.NAME` or `env["NAME"]`, or an index that is not a literal string such as `env[name]` (CBK-0579). The two kinds of rule differ for a text that has `extends`: CBK-0573 to CBK-0577 and CBK-0578 depend on the step's own text, so `codebase check --contract` finds them in that text alone; CBK-0579 depends on the whole contract, since a layer may declare the name, so it is looked for in the merged contract, and `check --contract` leaves it, for a text with `extends`. A `matrix` or a `when` is a value of the step's table, which a later text replaces whole with the rest of the step (a table is not merged key by key).

In the plan, an instance is a step as above, plus, only when it has them: `matrix` (the value of each axis), `when` (as written), `when_value`, `when_inputs` (the names of `env`, never a value, and the values of `ci`, `git`, `platform` and `affected` the expression used) and `reason` (`when` or `platform`). A task instance has `matrix` (its literal axes). The text form puts `  when `<expression>` is true` or `is false` and `  skipped: <reason>` after the count of tasks. A workflow with no `matrix` and no `when` has none of these fields: its plan is byte for byte the plan it was, and needs neither a platform nor `git`. The platform of the plan is `--platform <id>`, the same option and the same function as `codebase run --platform`, and the machine's by default; a machine that is none of the platforms of the tools, with a `matrix` or a `when` and no `--platform`, is an environment error like it is for `codebase run`.

CBK-0573: an axis of a `matrix` has a name that is not valid, or the `matrix` has more than 4 axes or none.

CBK-0574: the values of an axis: none, a duplicate, one that is not valid, more than 64, or not a list of strings.

CBK-0575: the `project` axis is not a selector: not a string, or a string that does not read as one.

CBK-0576: the `platform` axis names an id that is not a platform.

CBK-0577: a `matrix` on a gate (`targets = []`).

CBK-0554: a `matrix` on a step whose targets include the built-in step `codebase:check`: a built-in is planned once for the whole run, so a matrix over it would mean nothing (MIS-0060). It depends on the step's own text, like CBK-0573 to CBK-0577.

CBK-0578: a `when` that is not a CEL expression; the message gives the position in the expression.

CBK-0579: a `when` reads a name of `env` that `[env]` does not declare, or indexes `env` with something other than a literal string.

CBK-0362: a `when` that cannot be evaluated for an instance: the instance is named, with the position in the expression when there is one (a name outside the API, a key of `env` that is not set, a type error). Exit 2.

CBK-0363: a `when` that gives a value that is not a bool. Exit 2.

CBK-0364: a `when` that exceeds the budget of 200 000 iterations or its deadline, or the `when` of a plan that pass their total deadline of 10 s. Exit 2.

## Output

`codebase plan <target>... [--platform <id>]`: `--platform` is the platform the `matrix` and `when` of the steps see, the same option as `codebase run --platform`; the machine's by default. It changes nothing for a workflow with no `matrix` and no `when`.

`--format text` (the default) is one line per built-in step of a workflow (`codebase:check`), then one line per task, in order, with what it needs:

```text
packages/core#build
packages/lib#build  needs packages/core#build
apps/app#test  needs apps/app#build, packages/lib#build
```

`--format json` is `codebase-plan/1`, whose JSON Schema is `schema/codebase-plan-1.json`: `schema`, `targets` (as given), `tasks` (in order, each with the fields above) and `edges` (`from` needs `to`, sorted by the position of `from`, then of `to`). Two optional fields came with the workflows (MIS-0033), absent when empty, so that the plan of targets that name no workflow is unchanged: `workflow_steps` of a task, the steps that select it (`workflow`, `position` from 1, `step` as written), sorted (a task that a target that is no workflow selects, or that only a `needs` brings, has none of its own); and `builtins`, the built-in steps, each with its `id` (`codebase:check`) and its `workflow_steps`. The built-in steps are listed under `builtins`, not under `tasks`: they have no project, no command of the contract and no edge, so a consumer that runs a plan must run both, the tasks of `tasks` and the steps of `builtins` (`codebase run` runs them; a consumer that reads `tasks` alone silently skips `codebase:check`). Errors go to stderr in either format.

| Exit | Meaning |
| --- | --- |
| 0 | the plan was printed |
| 1 | a plan error below (a `matrix` of more than 256 instances, CBK-0705, or one that leaves none, CBK-0706, included), or a manifest that cannot be read |
| 2 | `codebase.toml` or a layer of `extends` is invalid or cannot be read, a workflow problem of CBK-0539 included, and a `matrix` or a `when` that is not valid (CBK-0573 to CBK-0579), a `ready_when` the contract refuses (CBK-0108); a `when` that cannot be evaluated (CBK-0362 to CBK-0364); a usage error (`--affected` without `--base`, or the reverse); `--base` names no commit (CBK-0702) |
| 4 | the environment: no `git`, not a repository, no clock; with `--affected`, a shallow clone without the base or its merge base (CBK-0701), unrelated histories (CBK-0703), a change `git` cannot read (CBK-0704) |

## Affected tasks

`codebase plan <target>... --affected --base <rev>` keeps, of the tasks the targets select, those that the change from `<rev>` to the working tree can reach (`design/06` section 9, MIS-0039), and plans them with the tasks they need. `codebase run ... --affected --base <rev>` runs that plan (`docs/run.md`). The rule is DEC-0055's: the affected tasks are always a superset of the tasks whose inputs, definition or needed tasks really changed, never a subset. A task reported affected may not have changed; a task that is not reported could not have.

`--affected` and `--base` go together: one without the other is a usage error (exit 2). `<rev>` is anything `git rev-parse --verify <rev>^{commit}` accepts: a sha, a branch, `origin/main`, a tag.

### What changed

With `M` the merge base of `<rev>` and `HEAD` (`git merge-base`), the changed paths are the union of the paths that differ between `M` and `HEAD` (`git diff --name-only --no-renames -z`: a rename is its old and its new path, a change of mode is a change), between `HEAD` and the index, between the index and the working tree, and the untracked files that are not ignored. They are the paths of the whole repository, made relative to the root of the workspace (the directory of `codebase.toml`, where `codebase plan` runs; it may be a subdirectory of the git repository, `git rev-parse --show-prefix`): a path outside the workspace starts with `../`, matches no input of a project, and reaches the tasks with no inputs or with an unsupported entry. They are `/` separated, sorted by bytes, each once.

The working tree is always included: `codebase run` runs what is on disk, so a change that is not committed must count. This departs on purpose from the opt-in `--include-uncommitted` of `design/06` section 9, which would give a subset of what the run sees; there is no such flag. Every `git` command is run by `codebase-vcs` (DEC-0046), with `-z` wherever a path is printed; no network is reached. The contract and the workspace model at `M` are read from the object database (`git ls-tree`, `git cat-file --batch`), with no checkout: the files of the tree of `M` under the workspace's directory, as `codebase plan` reads the index.

### Which tasks are affected

A task of the plan at `HEAD` is affected when one of these holds; each is a superset rule, and the reasons are recorded:

1. **input**: a changed path matches an entry of its `inputs`, a glob relative to the project's directory, or to the root when it starts with `/` (`*`, `?`, `**`; an entry that names a directory reaches the files under it). An exclusion `!pattern` is ignored: it can only remove paths (and the merge of layers may drop it already, below). An entry the matcher cannot read (`^:outputs`, `@file:` sets, `{a,b}`, `[ab]`, a `..` after a glob) makes the task affected by any changed path (**unsupported-input**).
2. **no-inputs**: a task with no `inputs` is affected by any changed path: it may read anything.
3. **manifest**, **lockfile**, **dependency-project**: a changed path is a manifest of the task's project; or a lockfile of an ecosystem of the project, by file name wherever it is (npm: `package-lock.json`, `npm-shrinkwrap.json`, `yarn.lock`, `pnpm-lock.yaml`, `bun.lock`, `bun.lockb`; Cargo: `Cargo.lock`), whole: no pruning of lockfile entries, which is the business of the cache key (`design/06` section 4.1); or it belongs to a project the task's project depends on, directly or not, through the project edges of the model (manifests and `depends_on`) at `M` or at `HEAD`. A path belongs to the deepest project whose directory holds it.
4. **global**: a changed path is `codebase.lock`, a manifest of `tools/` (`tools/<name>.toml`), or an environment file of `[env] files` or of the task's `env.files`; or `[env]` or `[toolchain]` of the merged contract differ between `M` and `HEAD`. A change of `codebase.lock` is global whatever it touches.
5. **definition**: the resolved task (every field of "Resolved tasks" above but `defined` and `provenance`, `needs` as resolved task ids) differs from the one at `M`, or the task does not exist at `M`. A project whose path changed is a removed project and a new one: every task of the new path is affected.
6. **everything**: when the plan at `M` cannot be computed (its `codebase.toml` absent or invalid, a workflow problem, a model that cannot be built, a task problem at `M`), or when `extends` or the `[[layer]]` entries of `codebase.lock` differ between `M` and `HEAD`, every task is affected, with the reason. When they are the same, the fragments of the layers at `HEAD` are those at `M`: the lock pins each layer by the hash of its content (DEC-0015), so no layer is fetched again.
7. **needs**: a task it needs, directly or not, is affected.

An affected task the targets select is a root. The plan is the closure of the roots over `needs`, in the order of a plan: a task a root needs that is not affected itself is still planned (unless the local cache restores them, `docs/cache.md`, its outputs must be made), with no reason. No root: an empty plan, exit 0. The built-in step `codebase:check` of a workflow is kept when at least one path changed.

The rules are in the crate `codebase-plan` (`plan_affected`, `analyse`), with no I/O: the binary gives it the repository at `HEAD`, the repository at `M` (or why every task is affected) and the changed paths. The analysis is done before any task starts.

### Output

The JSON gains two optional fields, absent without `--affected`, so that every other plan is unchanged byte for byte:

- `affected`, at the top: `base` (as given), `merge_base` (the full id of `M`), `head` (the full id of `HEAD`), `changed` (the changed paths) and `everything` (the reason of rule 6, absent when it did not apply);
- `affected_by` of a task: its reasons, one per kind, sorted by kind, absent for a task planned only because a root needs it. A reason is `{ "kind": ... }`, the kind one of `definition`, `dependency-project`, `everything`, `global`, `input`, `lockfile`, `manifest`, `needs`, `no-inputs`, `unsupported-input`, with `path` (the first changed path behind it, in byte order) and `count` (how many changed paths are behind it), or `task` for `needs` (the first affected task it needs, in the order of the plan), or `entry` for `unsupported-input` (the entry as written) and for a `global` reason that is `[env]` or `[toolchain]`.

The text is the plan's, after one line `affected since <merge_base> (<base>): <n> changed paths`, each affected task followed by `  affected by ` and its first reason:

```text
affected since 3f1c...e9 (main): 1 changed paths
packages/core#build
packages/lib#build  needs packages/core#build  affected by input packages/lib/src/index.ts
```

Both formats are the same on every system for the same repository state: no absolute path, no time, LF only.

### Limits of `--affected`

- No pruning of lockfile entries: a lockfile that changed affects every project of its ecosystem.
- Unsupported inputs (`^:outputs`, `@file:`, braces, brackets) and tasks with no inputs are affected by any change.
- Environment values are not seen: `[env] pass` and `hashed` take their values from the environment, not from git, so a change of a value does not affect a task.
- The head is always `HEAD` and the working tree; there is no `--head`. The workspace model at `HEAD` is read from the index, as for any plan: a manifest that is not added yet is not a project, but its path is a changed path, and rules 1 to 4 see it.
- A layer is never fetched: rule 6 instead.
- A workspace in a subdirectory of the repository is compared with its own files at `M` (fix round 1 of MIS-0039; before, the paths kept the subdirectory and no input matched them).
- What git does not report is not seen: a file inside a submodule (the change is the submodule's path, which an input matches only as a path, `vendor/**` but not `vendor/*.ts`), a file marked `skip-worktree` or `assume-unchanged`, and an ignored file a task reads (ignored files are out of scope, as `include_ignored` is).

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
- CBK-0680: `ready_when` on a task that is not `persistent = true`. A task that ends by itself is ready when it has passed. Fix: add `persistent = true`, or remove `ready_when`.
- CBK-0681: a `ready_when` that is not valid on the merged task: none of `port`, `log` and `http`, a port outside 1 to 65535, an empty `log`, an `http` that does not start with `http://`, has no host or has user information, a `timeout` that is not a duration or is over `1h`. One error for each problem. Fix: give at least one probe with a value in range.
- CBK-0682: a task `needs` a persistent task that has no `ready_when`. Such a service is ready as soon as it starts, and a task that waits for it would race it, which Codebase does not hide. Fix: give the service a `ready_when`, or remove the `needs` entry.
- CBK-0683: a persistent task has `retries` or `timeout`. A service does not end by itself, so a timeout would kill it and a retry would restart it; the time it has to be ready is `ready_when.timeout`. Fix: remove them.
- CBK-0684: an `interactive = true` task that needs, directly or through other tasks, a persistent task. The service would write to the terminal the interactive task owns. The message names the services. Fix: remove `interactive`, or the `needs` path to the service, and run the service in another terminal.
- CBK-0701: `--affected` in a shallow clone (`git rev-parse --is-shallow-repository`) that does not have the revision of `--base`, or that has it and `HEAD` but not their merge base, because the history is cut. The message says which. What changed cannot be known, and neither "nothing" nor "everything" would be true, so it is an error, exit 4, never a fallback. Fix: fetch the history, `fetch-depth: 0` in the `actions/checkout` step of GitHub Actions, or `git fetch --unshallow` (or fetch the revision with enough depth, `git fetch --deepen=<n> origin <rev>`).
- CBK-0702: `--base` names no commit of a repository that is not shallow (`git rev-parse --verify <rev>^{commit}` fails: a typo, a branch never fetched; a revision that starts with `-` names none). Exit 2, the revision quoted with its control characters escaped. Fix: correct the revision, or fetch it.
- CBK-0703: the revision of `--base` and `HEAD` have no common ancestor in a repository that is not shallow (unrelated histories): the change is read from their merge base, and there is none. Exit 4. Fix: give a revision of the history of `HEAD`.
- CBK-0704: the change cannot be read: `HEAD` points to no commit (a repository with no commit yet), or a `git` command of `--affected` fails (the changed paths, the files at the merge base). Exit 4. Fix: make a first commit; run `git status` and `git log -1` to see what fails.
- CBK-0705: the `matrix` of a step makes more than 256 instances (the product of its axes, counted before anything is expanded). Exit 1. Fix: split the step, or give an axis fewer values.
- CBK-0706: the `project` axis of a `matrix` leaves no instance: no project its selector matches has a task the targets of the step select. Exit 1. Fix: correct the selector (`codebase workspace` lists the projects, their kinds, tags and languages) or the targets.

## Limits

Inputs and outputs are carried as text: globs are not expanded, `^:outputs` and `@file:` sets are not resolved. `persistent` and `ready_when` are checked (above) and acted on by `codebase run` (`docs/run.md`, "Long-running tasks"); `interactive` is checked (above) and acted on by `codebase run` too (`docs/run.md`, "Interactive tasks"). There is no toolchain identity, no key and no cache in the plan (`codebase run` computes the keys when the tasks are ready; the cache is on by default, DEC-0066, and `--no-cache` or `[cache] enabled = false` turn it off): the key of each task is printed by `codebase explain hash` (`docs/cache.md`), which reads the plan and the files, and `codebase plan` prints what it printed. `--affected` is described above ("Affected tasks"). `matrix` and `when` of the steps (`design/06` section 14, as DEC-0058 settles them) are expanded and evaluated here, from the values the binary gives (`docs/plan.md`, "`matrix` and `when`"): at most 4 axes of 64 values, 256 instances of a step. The plan reads no environment, no `git` and no clock itself.

When a layer and the repository state the same list, the merge of the layers (`design/02` section 6) drops the entries of both that start with `!`: an exclusion such as `"!src/gen/**"` in `inputs` is then lost. The `"!replace"` of an override is read from the text where it is written, so it applies all the same.

`"!replace"` is a marker only as the first entry of an override's `inputs`. Anywhere else (a later entry, a second `"!replace"` after the first, the `inputs` of `[tasks.<name>]`) it is kept as a literal input, carried as text like any other.

In the text output and in the errors, every control character of a name, an id or an entry (ESC, BEL, a newline...) is written `\u{..}`; the JSON escapes them as JSON does.
