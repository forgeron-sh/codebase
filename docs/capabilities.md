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

The template knows `{files}`, `{project}` and `{config}`; `{{` and `}}` are literal braces. Any other placeholder, or a brace that closes nothing, is CBK-0651 with the closest placeholder. `parse` is one of `sarif`, `cargo-json`, `regex`, `json-path`, `unified-diff`; without it the exit code is the verdict. `regex` needs `pattern` (and may take `severity`, `rule` and `message`); `json-path` needs `items`, `path` and `message` (and may take `line`, `column`, `severity`, `rule`); the others take no option. An unknown parser, a missing option or an option the parser does not read is CBK-0652.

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

`engine` is one name: a list is CBK-0654 (one engine per capability for now). `settings` and `native` are free tables when they are merged; an engine whose adapter names a renderer turns them into its own config when the task is made ("Rendering the settings" below). A capability name that no layer defines, anywhere in the contract, is CBK-0650 with the closest known name; it is a contract error of every command that loads the contract, exit 2, as the problems of the workflows are (MIS-0035, MIS-0036).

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

The task runs the `run` template of `<capability>.check` with `{project}` the project's path from the root (`.` for the root project) and `{files}` `.`, in the project's directory, with the environment, slots, cache and summary of any task. Its `inputs` are the `selects` of the engine, there is no `outputs`, and `cache` is on. A task whose `tool` is `rust` passes `CARGO_HOME` and `RUSTUP_HOME`, as the `fmt` task of the layer `rust` does. `defined` and `provenance` of the resolved task say the engine file and its layer produced it. `{config}` is the path of the rendered config when the engine has a renderer (below), and CBK-0663 when it has none. Nothing is installed, and the task writes no file of the repository.

The key of the task has the component `engine` (`docs/cache.md`).

### What a run reports

After each attempt of such a task (and after a cache hit, from the replayed log, not from a stored copy), the standard output of the task, or its standard error when the standard output is empty, is read by the parser the table names (`parse`, `parse_options`; a table with no `parse` has no diagnostics and the exit code is the verdict). The runner adds `root`, the repository root, so that an absolute path becomes relative, and, for `sarif`, `fallback_path` (`codebase.toml`). Each diagnostic is stamped with the capability, the engine and the pin of the tool (`rust-toolchain.toml`'s channel, or the version of the entry). The diagnostics are printed after the summary as findings, grouped by task (code CBK-0664, the engine, its version and the rule in the detail), and are written in the run JSON as the list `diagnostics` of the task (`docs/run.md`). The report never changes what a task is: the exit code of the run is the tasks'.

### The first engine

`layers/base/capabilities/format.toml` defines `format` (scope `files`, modes `check` and `fix`, speed `fast`, result `diagnostics+edits`, no recommended engine). `layers/rust/engines/rustfmt.toml` provides it with `tool = "rust"`, `selects = ["**/*.rs"]`, and `[config] render = "rustfmt-toml"` and `[format.check]` running `cargo fmt --check -- --config-path "{config}" --color never` in the project's directory (which checks that package only, not the workspace or its path dependencies), looked for in the places rustup and Homebrew use, as the PATH of a task holds no `cargo`; `parse = "unified-diff"`, one diagnostic per hunk. The rust layer sets it as the engine of `format` in a fragment (`rules/rust-toolchain-file/rule.toml`). There is no `fix` table: fixing is MIS-0102. The kind `crate` of the rust layer requires `format` and `lint` (MIS-0103); this repository requires both of `kind:library` and `kind:binary`.

`layers/rust/engines/clippy.toml` provides `lint` with `tool = "rust"`: `cargo clippy --message-format=json --all-targets -- -D warnings` in the project's directory, which checks that package only. `parse = "cargo-json"`: one diagnostic per message, at its primary span, with the clippy rule (`clippy::needless_return`) in its rule. Its `selects` are the sources of the project, `Cargo.toml`, and from the root `Cargo.toml`, `Cargo.lock`, `clippy.toml`, `.clippy.toml` and `rust-toolchain.toml`, so a change of any is a miss. There is no `[config]`: clippy reads the root `clippy.toml`, and the settings of `lint` are not rendered. cargo prints a warning of library code once for the lib and once for its tests, so the command removes the repeated messages. A task that fails is never cached, so a crate with a warning is run again. The rust layer sets it as the engine of `lint` in the same fragment as rustfmt, together with `[toolchain] rust = { from = "rust-toolchain.toml" }`.

### The engines of TypeScript

`layers/ts/engines/oxfmt.toml` and `prettier.toml` (MIS-0101) both provide `format`: two engines of one capability. The `ts` layer sets `oxfmt` (a fragment, in `rules/versions-exact/rule.toml`: a layer merges only the `rule.toml` of its rules, and a rule needs fixtures); a repository switches to Prettier with `engine = "prettier"` in its own `[capabilities.format]`, the one line that changes in the contract, provided `[toolchain.tools]` holds both tools (and `node`, which Prettier's script needs). The `ts` kinds require `format` of no kind yet: that comes with the lint and test engines, and `examples/shop` stays strict-clean.

| | `oxfmt` | `prettier` |
| --- | --- | --- |
| `tool` | `oxfmt` (`registry/tools/oxfmt.toml`, a native binary named with its target triple) | `prettier` (`registry/tools/prettier.toml`, a script that needs `node`) |
| renderer | `oxfmt-json`, file `oxfmtrc.json`, read with `-c` | `prettier-json`, file `prettierrc.json`, read with `--config` |
| check | `--list-different` on the globs of `selects` (`ts`, `tsx`, `mts`, `cts`, `js`, `jsx`, `mjs`, `cjs`) | the same |
| output | the path of each file that would change, one per line | the same |
| `parse` | `regex`, one diagnostic per path at line 1, column 1 (the tools print no line), rule `format`, severity `warning`, the same message for both | the same |
| certified | 0.82.0 (oxfmt is below 1.0) | 3.10.2 |

Both `check` commands write nothing, and read the files of the project from its directory. oxfmt's command finds its binary by the `oxfmt-*` prefix on the PATH of the task, and Prettier's checks that `node` is there; neither runs on Windows, which has no `sh`. The tool config of the tree (`.oxfmtrc.json`, `.prettierrc`, `prettier.config.js`...) is not read: `codebase explain engine` lists it as ignored. The output of each tool, captured from the real tool, is in `crates/codebase-diagnostic/tests/fixtures/oxfmt/` and `prettier/`, and `crates/codebase/tests/engine_ts_format.rs` checks that both engines report the same paths and the same severity for the fixture `tests/fixtures/ts-format`, that the two rendered configs are the goldens of `tests/golden/ts-format/`, and that the two contracts differ by one line.

## Rendering the settings

An engine file may say `[config] render = "<renderer>"`, one of `rustfmt-toml`, `oxfmt-json` and `prettier-json`. For a task of that engine, the settings of the capability for the project (the repository's `[capabilities.<name>]`, then the kind's, then the project's, each key replaced by the later table's) are rendered into the engine's own config when the task is made, and `codebase run` writes it under `.codebase/engines/<engine>/<digest>/<file>` before any task starts. `<digest>` is the SHA-256 of the bytes of the file. `{config}` in the template is the path of that file from the project's directory (`../../.codebase/engines/rustfmt/<digest>/rustfmt.toml` for `crates/x`), so the command, and so the key, hold the digest. The directory is ignored by git: this repository's `.gitignore` and the one the layer `base` seeds say `.codebase/engines/`.

The file holds, in this order: the translated `settings`, then `native`, then the keys of `native_file`. A key set by two of them is CBK-0667, never a silent override. `native` is passed through, in the engine's own keys, as TOML or as JSON by the syntax of the renderer. `native_file` is a path from the root of the repository: relative, with no `..`, and inside the root once links are followed; the file is read when the task is made, must be UTF-8 text in the syntax of the renderer (TOML for `rustfmt-toml`, one JSON object for `oxfmt-json` and `prettier-json`) and at most 1 MiB. Anything else is CBK-0668. A tool that would find its own config file in the tree reads the rendered one instead: `--config-path` makes `rustfmt` ignore a `rustfmt.toml` or `.rustfmt.toml` of the project or of a parent directory, and `codebase explain engine` lists those files as `ignored`.

The vocabulary of `format` is small on purpose (`design/19`, section 5, DEC-0085 level 2):

| Setting | Value | `rustfmt-toml` key | `oxfmt-json` and `prettier-json` key |
| --- | --- | --- | --- |
| `line_width` | an integer from 1 to 1000 | `max_width` | `printWidth` |
| `indent.style` | `space` or `tab` | `hard_tabs` (`false` or `true`) | `useTabs` (`false` or `true`) |
| `indent.width` | an integer from 1 to 16 | `tab_spaces` | `tabWidth` |
| `quotes` | `double` or `single` | none: stable rustfmt cannot say it (CBK-0666) | `singleQuote` (`false` or `true`) |
| `line_endings` | `lf`, `crlf` or `auto` | `newline_style` (`Unix`, `Windows`, `Auto`) | `endOfLine` (`lf`, `crlf`, `auto`); `auto` for `oxfmt-json` is CBK-0666: oxfmt does not support it |

`indent` is a table: `indent = { style = "space", width = 2 }`. The settings are written to the file in this order. The other capabilities have no vocabulary yet: a setting of `lint` or `test` for an engine with a renderer is CBK-0665, and the engine's own settings go in `native`. The edition of the code is not a setting: `cargo fmt` takes it from the package's `Cargo.toml`.

What a setting that is not given becomes is the tool's own default, and the defaults differ: oxfmt's `printWidth` is 100 and Prettier's is 80 (`tabWidth`, `useTabs`, `singleQuote` and `endOfLine` agree: 2, `false`, `false`, `lf`). A swap between the two engines changes the width of a project that sets no `line_width`: set it. Both tools also read `.editorconfig` for what the rendered file does not say.

All of it is found when the task is made, before anything runs, by `codebase plan` and `codebase explain` as well as by `codebase run`: the plan writes nothing.

## `codebase explain engine <capability> [<project>...] [--format text|json]`

For each project that requires the capability (or the projects named), whose engine runs, it prints: the engine and the pin of its tool (`rust 1.93.0`, from the toolchain); the command with `{config}` filled in; each translated setting with the engine key it became (`line_width = 80  ->  max_width = 80`); the native settings, with where each came from (`native` or the `native_file`) and the `native_file`; the rendered path and its digest (`sha256:<hex>`, the one `explain hash` shows in the component `engine`); and each tool config file the rendered config makes the tool ignore (`ignored  rustfmt.toml`). An engine with no renderer says so. Using the native escape hatch is allowed and visible here: a repository whose settings are mostly `native` gains little from swapping engines.

`--format json` is `codebase-explain-engine/1` (`schema/codebase-explain-engine-1.json`). Nothing is run and nothing is written: the config is rendered in memory. Exit codes: 0 printed; 1 a project that does not exist, or settings that cannot be rendered (CBK-0663, CBK-0665 to CBK-0668, printed as the plan prints them); 2 `codebase.toml` is invalid, or the capability is defined by no layer (CBK-0650); 4 no git repository or no clock.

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

The base layer (1.5.0) defines the capabilities `format`, `lint` and `test`. None recommends an engine yet. The kind `crate` of the `rust` layer requires `format` and `lint` since rust 1.6.0 (rustfmt and clippy); the other official layers require none. A repository opts in with `requires_capabilities` on a kind, and chooses an engine as above.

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
| CBK-0662 | the `pattern` of a `regex` adapter that is not a regex or lacks `path`, or lacks `message` while the adapter gives no `message` option; found when the task is made |
| CBK-0663 | a `{config}` in a template of an engine with no `[config] render`; a `[config] render` that names a renderer Codebase does not have (the known ones are listed); the path of the rendered config has a character a shell reads, so it cannot be written into a command |
| CBK-0664 | the code a diagnostic of an engine is printed with |
| CBK-0665 | a setting that the vocabulary of its capability does not have (the closest known one is named), or a value the setting does not accept; found when the task is made |
| CBK-0666 | a setting of the vocabulary that the renderer cannot translate (`quotes` for `rustfmt-toml`), or a value of it that the tool has no equivalent of (`line_endings = "auto"` for `oxfmt-json`); names the renderer and the settings it translates, or the values it has |
| CBK-0667 | a key of the engine's config set by two of the settings, `native` and `native_file`; names both |
| CBK-0668 | a `native_file` that is missing, unreadable, not UTF-8, not in the syntax of the renderer, larger than 1 MiB, or outside the repository (an absolute path, a `..`, a link that leaves the root) |
| CBK-0326 | a finding of `check`: a required capability that no engine provides and no waiver excuses |

The shared codes keep their meaning: CBK-0102 unknown key, CBK-0107 and CBK-0108 invalid type or value, CBK-0109 duplicate, CBK-0110 to CBK-0113 waivers, CBK-0115 not an exact version, CBK-0120 and CBK-0121 locked.
