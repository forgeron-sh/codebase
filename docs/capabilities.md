# Capabilities and engines: the model and `codebase capabilities`

A **capability** is a named duty of a project (`format`, `lint`, `secrets`...). An **engine** is a tool that provides capabilities, described as data (DEC-0071, `design/19`). This page is the model as MIS-0093 builds it: the files, the contract sections, how an engine is resolved, and the codes. `codebase capabilities` installs, finds and runs nothing. The engines run through `codebase run <capability>` (MIS-0098, "An engine as a task" below); the rule `capability-missing` of `codebase check` (MIS-0099) is at the end of this page.

## Files of a layer

A layer may carry, at the top of its directory, `capabilities/<name>.toml` and `engines/<name>.toml`. Both files have `schema = 1`, refuse unknown keys (CBK-0102, with the closest known key) and are named after what they define (CBK-0655). A file of a later layer replaces the file of the same name of an earlier one, as a later layer overrides an earlier one everywhere (DEC-0016). The schemas are `schema/codebase-capability-1.json` and `schema/codebase-engine-1.json`, generated from the Rust types.

### `capabilities/<name>.toml`

| Key | Meaning |
| --- | --- |
| `name` | the capability, as the file name: a lowercase word with digits and dashes |
| `description` | one sentence |
| `scope` | `files`, `project` or `repository` |
| `modes` | a non-empty subset of `check` and `fix` |
| `selectors` | the projects it applies to: `kind:`, `lang:`, `tag:`, `path:` selectors or `*`, any of them selects; none means every project. A project they do not select is not required to have the capability, in `check` and in `codebase capabilities` (the line is left out) |
| `speed` | `fast`, `normal` (the default), `slow` or `network` |
| `result` | `diagnostics`, `diagnostics+edits` or `verdict` |
| `recommended_engine` | the engine that `engine = "recommended"` resolves to, and that decides when no level names one |

### `engines/<name>.toml`

| Key | Meaning |
| --- | --- |
| `engine` | the engine, as the file name |
| `provides` | the capabilities it provides; each is defined by a layer (CBK-0650) |
| `tool` | the entry of `[toolchain]` the engine runs with: `node`, `bun`, `rust`, `go`, `python`, or a name of `[toolchain.tools]`; checked by name when a task is made (CBK-0660), never fetched |
| `selects` | globs of the files it reads |
| `speed` | as for a capability |
| `certified` | `{ min, max }`, exact versions, `min` not above `max` |
| `[config] render` | the name of the renderer of the common settings (MIS-0100) |
| `[<capability>.<mode>]` | one table per provided capability and mode (`check`, `fix`), see below |

A provided capability has at least one mode table, and a mode table names a mode the capability allows and a capability the engine provides (CBK-0653, with the closest name). A mode table has `run` (a command template), `files` (`project`, `staged` or `staged-or-project`: how `{files}` is filled), `parse` and `parse_options`.

The template knows `{files}`, `{project}` and `{config}`; `{{` and `}}` are literal braces. Any other placeholder, or a brace that closes nothing, is CBK-0651 with the closest placeholder. `parse` is one of `sarif`, `cargo-json`, `regex`, `json-path`, `unified-diff`; without it the exit code is the verdict. `regex` needs `pattern` (and may take `severity`); `json-path` needs `items`, `path` and `message` (and may take `line`, `column`, `severity`, `rule`); the others take no option. An unknown parser, a missing option or an option the parser does not read is CBK-0652.

## Sections of the contract

```toml
[kinds.library]
requires_capabilities = ["format", "lint"]      # every project of the kind must have them

[kinds.library.capabilities.lint]               # a kind may choose an engine
engine = "clippy"

[capabilities.format]                           # the repository
engine = "recommended"                          # a name, or the engine the capability recommends
prefer = "fast"                                 # fast | thorough
settings = { line_width = 100 }                 # common settings, in the capability's vocabulary
native = { }                                    # the engine's own settings, passed through
native_file = "tools/fmt.toml"                  # or a file of the engine's own syntax
locked = true                                   # a later layer or the repository cannot override it

[project."packages/legacy".capabilities]
lint = { waive = "generated tree", expires = "2027-02-01", owner = "@elydelva" }
```

`engine` is one name: a list is CBK-0654 (one engine per capability for now). `settings` and `native` are free tables: they are carried and merged here, and a later mission defines the vocabulary and renders them. A capability name that no layer defines, anywhere in the contract, is CBK-0650 with the closest known name; it is a contract error of every command that loads the contract, exit 2, as the problems of the workflows are (MIS-0035, MIS-0036).

A waiver of a capability follows DEC-0017: `waive`, `expires` and `owner` come together (CBK-0110), `expires` is a date (CBK-0113), not past (CBK-0111, a finding of the run rather than an error of the contract, as for a rule's waiver) and at most `[policy] waiver_max_days` (90 by default) from today (CBK-0112). A waiver of a locked capability is CBK-0121.

## Merging and resolution

Tables merge by key, later over earlier (DEC-0016). A layer sets an engine in a contract fragment (`rules/<name>/rule.toml`, which may carry any table of the contract; the format of a layer does not change). A key of a locked capability that a later text changes is CBK-0120.

The engine of a capability of a project is the first of these that names one:

1. the project's own table, `[project."x".capabilities.<name>]`;
2. its kind, `[kinds.<kind>.capabilities.<name>]`;
3. the repository, `[capabilities.<name>]` of `codebase.toml`;
4. the layers, the last layer of `extends` first (a later layer overrides an earlier one);
5. the `recommended_engine` of the capability.

`engine = "recommended"` at any level means the `recommended_engine` of the capability; the level that wrote it is the one that decided. The result says which level decided.

## An engine as a task

For each project and each capability its kind requires (`requires_capabilities`) whose engine resolves (`codebase capabilities` says `ok`), when the engine has a `check` table whose `files` is absent or `project`, the plan has one task, named after the capability: `crates/x#format`. `codebase plan format`, `codebase run format`, `codebase explain hash format` and `--affected` see it like any task. A `[tasks.<capability>]` or `[project."x".tasks.<capability>]` of the contract replaces it: the explicit task wins and is the only one, with no message. A `staged` or `staged-or-project` table makes no task here (the hooks do, MIS-0094). A plan of a repository whose kinds require nothing is what it was.

The task runs the `run` template of `<capability>.check` with `{project}` the project's path from the root (`.` for the root project) and `{files}` `.`, in the project's directory, with the environment, slots, cache and summary of any task. Its `inputs` are the `selects` of the engine, there is no `outputs`, and `cache` is on. A task whose `tool` is `rust` passes `CARGO_HOME` and `RUSTUP_HOME`, as the `fmt` task of the layer `rust` does. `defined` and `provenance` of the resolved task say the engine file and its layer produced it. A `{config}` in a template is refused when the task is made (CBK-0663: rendering a config is MIS-0100). Nothing is installed and no file of the repository is written by the task.

The key of the task has the component `engine` (`docs/cache.md`).

### What a run reports

After each attempt of such a task (and after a cache hit, from the replayed log, not from a stored copy), the standard output of the task, or its standard error when the standard output is empty, is read by the parser the table names (`parse`, `parse_options`; a table with no `parse` has no diagnostics and the exit code is the verdict). The runner adds `root`, the repository root, so that an absolute path becomes relative, and, for `sarif`, `fallback_path` (`codebase.toml`). Each diagnostic is stamped with the capability, the engine and the pin of the tool (`rust-toolchain.toml`'s channel, or the version of the entry). The diagnostics are printed after the summary as findings, grouped by task (code CBK-0664, the engine, its version and the rule in the detail), and are written in the run JSON as the list `diagnostics` of the task (`docs/run.md`). The report never changes what a task is: the exit code of the run is the tasks'.

### The first engine

`layers/base/capabilities/format.toml` defines `format` (scope `files`, modes `check` and `fix`, speed `fast`, result `diagnostics+edits`, no recommended engine). `layers/rust/engines/rustfmt.toml` provides it with `tool = "rust"`, `selects = ["**/*.rs"]`, and `[format.check]` running `cargo fmt --check -- --color never` in the project's directory (which checks that package only, not the workspace or its path dependencies), looked for in the places rustup and Homebrew use, as the PATH of a task holds no `cargo`; `parse = "unified-diff"`, one diagnostic per hunk. The rust layer sets it as the engine of `format` in a fragment (`rules/rust-toolchain-file/rule.toml`). There is no `fix` table: fixing is MIS-0102. The layers require `format` of no kind (MIS-0099); this repository requires it of `kind:library` and `kind:binary`.

## `codebase capabilities [--project <id>] [--json] [--today <date>]`

For each project, one line per capability its kind requires:

```text
packages/a  format  fmt-a  recommended  ok
packages/b  lint    -      -            no engine
packages/c  format  fmt-a  recommended  waived until 2027-02-01
packages/c  lint    fmt-b  project      engine does not provide it
```

The columns are the project, the capability, the engine, the level that decided (`layer <source>` names the layer) and the status: `ok`, `no engine`, `waived until <date>` or `engine does not provide it` (the engine is unknown to the layers, or does not list the capability in `provides`). A waiver that is over excuses nothing: the status is the engine's, followed by `(waiver expired <date>)`. `--project` keeps one project; naming none is exit 1. `--json` is `codebase-capabilities/1` (`schema/codebase-capabilities-1.json`): per project, `project`, `kind` and `capabilities`, each with `capability`, `engine`, `decided_by` (`project`, `kind`, `repository`, `layer`, `recommended` or null), `layer`, `status` (`ok`, `no-engine`, `waived`, `engine-does-not-provide`), `waiver` and `waiver_expired`.

The command reads the contract, the layers and the workspace model. It does not need the tools installed, says nothing about whether they are, and writes nothing. Exit 0 whenever the table is printed; 1 for an unknown `--project`; 2 when `codebase.toml` or a file of a layer is invalid; 4 when there is no git repository or no clock.

## The rule `capability-missing`

`codebase check` reports, for each project, each capability its kind requires (`requires_capabilities`) whose line in `codebase capabilities` is `no engine` or `engine does not provide it` (CBK-0326). `ok` and `waived` give nothing; a waiver that is over excuses nothing, and the finding names its date. It is a warning until 2027-03-01 and an error from that date, whatever `[policy] severity_default` says, as the rules of the base layer are; `--strict` fails on the warning. The finding is attached to the project, says which capability, which kind and why (no engine is chosen, or the engine named does not provide it), and its fix names the two ways out: an `engine` in `[capabilities.<name>]`, or a waiver of the project with an owner and an expiry (DEC-0017). A `[[waiver]]` of the rule `capability-missing` removes a finding like any other. `check --staged` keeps the projects of the staged files.

The rule is built in, like `required-files`: it needs no `[[rule]]`, it appears in the count of rules only when a project requires a capability, and `check` runs it with no tool installed (it reads the contract, the layers and the model, as `codebase capabilities` does).

The base layer (1.5.0) defines the capabilities `format`, `lint` and `test`. None recommends an engine yet and no kind of the official layers requires one: a repository opts in with `requires_capabilities` on a kind, and chooses an engine as above. The `rust` layer requires its capabilities with its first engines (MIS-0100).

## Codes

| Code | Meaning |
| --- | --- |
| CBK-0650 | a capability that no layer defines (in the contract, in `requires_capabilities`, or in an engine's `provides`) |
| CBK-0651 | a command template with an unknown placeholder or an unbalanced brace |
| CBK-0652 | an unknown parser, or its options missing or unknown |
| CBK-0653 | a mode table the capability does not allow, for a capability the engine does not provide, or a provided capability with no table |
| CBK-0654 | `engine` written as a list |
| CBK-0655 | a capability or engine file that is not named after what it defines |
| CBK-0660 | the `tool` of an engine that `[toolchain]` and `[toolchain.tools]` do not hold; the plan names the engine, the tool and the entries there are |
| CBK-0661 | the output of an engine task that its parser could not read; names the engine, the parser and the pin of the tool, and changes nothing of the exit code |
| CBK-0662 | the `pattern` of a `regex` adapter that is not a regex or lacks `path`, `line` or `message`; found when the task is made |
| CBK-0663 | a `{config}` in a template of an engine that runs |
| CBK-0664 | the code a diagnostic of an engine is printed with |
| CBK-0326 | a finding of `check`: a required capability that no engine provides and no waiver excuses |

The shared codes keep their meaning: CBK-0102 unknown key, CBK-0107 and CBK-0108 invalid type or value, CBK-0109 duplicate, CBK-0110 to CBK-0113 waivers, CBK-0115 not an exact version, CBK-0120 and CBK-0121 locked.
