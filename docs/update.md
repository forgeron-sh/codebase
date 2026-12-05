# Updating a repository

A repository made by `codebase new` and `codebase add` records the version of each layer it came from in `codebase.lock`, and what each generated file looked like in `.codebase/answers.toml`. `codebase update` brings it to a newer version of its layers: it renders the old version and the new one, then merges them into your working tree file by file, according to the ownership of each file (`managed`, `regions`, `seeded`, `patch`), runs the migrations of the layers, and ends with `codebase check`.

The transcripts below are the three scenarios of the shop (`tests/update_shop.rs`, MIS-0017): the shop at layer v1.0.0 is updated to v2.0.0, where `base` is 1.7.0 and `ts` is 2.0.0. They are copied from `tests/expect/update/`, which the tests compare byte for byte.

## Is there an update? `check-update`

```text
$ codebase check-update
base 1.6.0 → 1.7.0 available (minor).
ts 1.0.0 → 2.0.0 available (breaking).
```

The exit code says it without parsing: `0` up to date, `10` a minor or patch update is available, `11` a breaking one, `2` the lock is invalid. It changes no file (`--json` gives the same answer as a versioned JSON).

## Update

Commit your work first: `codebase update` refuses a tree with uncommitted changes (`CBK-0414`). Then:

```text
codebase update --to base@v2.0.0 --to ts@v2.0.0 --to rust@v2.0.0
```

`--to <layer>@<tag>` names the version of each layer. Without it the latest tag is used. A new question of a layer is asked; `--defaults` takes its default. `--dry-run` prints the listing and the diffs and writes nothing.

### Scenario 1: you changed nothing the layers changed

```text
Updating 3 layers: base 1.6.0 → 1.7.0, ts 1.0.0 → 2.0.0, rust 1.3.0 → 1.3.0
created   .github/dependabot.yml (new in base 1.7.0)
updated   .github/workflows/check.yml (no local changes)
updated   .gitignore (no local changes)
kept      apps/.gitkeep (seeded: yours since creation)
created   apps/admin/CHANGELOG.md (new in ts 2.0.0)
created   apps/api/CHANGELOG.md (new in ts 2.0.0)
created   apps/storefront/CHANGELOG.md (new in ts 2.0.0)
kept      codebase.toml (yours, unchanged upstream)
kept      crates/.gitkeep (seeded: yours since creation)
merged    package.json (local + upstream, no conflict)
kept      packages/.gitkeep (seeded: yours since creation)
created   packages/catalog/CHANGELOG.md (new in ts 2.0.0)
created   packages/ui/CHANGELOG.md (new in ts 2.0.0)
kept      tsconfig.base.json (seeded: yours since creation)
migrated  tsconfig.base.json set compilerOptions.verbatimModuleSyntax (migration ts/2.0.0/strict-imports)
migrated  tsconfig.base.json set compilerOptions.noImplicitOverride (migration ts/2.0.0/strict-overrides)
Updated, no conflict.
```

One line per path, sorted. What the words mean:

| Word | What happened |
| --- | --- |
| `created` | a file that is new in the layer (or in a kind template, for each existing project) |
| `updated` | a `managed` file or a `regions` block that you had not changed: it is the new render |
| `merged` | your file and the layer both changed it, in different places or keys |
| `kept` | a `seeded` file is yours since creation and is never rewritten |
| `migrated` | a step of a migration changed the file (see [migrations](migrations.md)) |
| `conflict` | both sides changed the same lines or the same key: see below |

The update ends with `codebase check`, whose findings follow the listing. `codebase.lock` and `.codebase/answers.toml` now describe v2.0.0, `extends` in `codebase.toml` names the new tags, and `codebase check-update` says `Up to date.`

### Scenario 2: you changed what the layers changed

The shop runs its CI on its own runner (a local change of the managed workflow) and has its own `scripts.check` in `package.json` (a local change of a key that `base` patches). Both are committed. Version 1.7.0 of `base` changes the same line of the workflow and the same key:

```text
Updating 3 layers: base 1.6.0 → 1.7.0, ts 1.0.0 → 2.0.0, rust 1.3.0 → 1.3.0
created   .github/dependabot.yml (new in base 1.7.0)
conflict  .github/workflows/check.yml (both changed lines 10-15)
updated   .gitignore (no local changes)
kept      apps/.gitkeep (seeded: yours since creation)
created   apps/admin/CHANGELOG.md (new in ts 2.0.0)
created   apps/api/CHANGELOG.md (new in ts 2.0.0)
created   apps/storefront/CHANGELOG.md (new in ts 2.0.0)
kept      codebase.toml (yours, unchanged upstream)
kept      crates/.gitkeep (seeded: yours since creation)
conflict  package.json (key scripts.check changed on both sides)
kept      packages/.gitkeep (seeded: yours since creation)
created   packages/catalog/CHANGELOG.md (new in ts 2.0.0)
created   packages/ui/CHANGELOG.md (new in ts 2.0.0)
kept      tsconfig.base.json (seeded: yours since creation)
migrated  tsconfig.base.json set compilerOptions.verbatimModuleSyntax (migration ts/2.0.0/strict-imports)
migrated  tsconfig.base.json set compilerOptions.noImplicitOverride (migration ts/2.0.0/strict-overrides)
2 conflicts.
Resolve the conflicts, then run `codebase update --continue`. Undo everything: `codebase update --abort`.
Hand off to an agent: `codebase update --handoff`.
```

The exit code is `1`. The update wrote everything that does not conflict and left `codebase.lock`, `.codebase/answers.toml` and the `extends` of `codebase.toml` as they were: the repository still describes v1.0.0 until the update is finished. The state is in `.codebase/update/state.json` (git ignores `.codebase/update/`).

- A text file (`.github/workflows/check.yml`) holds git-style markers: `<<<<<<< yours`, `=======`, `>>>>>>> upstream <layer>@<version>`.
- A file patched by key (`package.json`) holds no marker: it keeps your value for the key, and `codebase update --status` lists the key until you decide.

A layer may patch several keys of one file (`patch = { toml_paths = [...] }`, MIS-0043), and a new version may patch a key the old one did not, as `rust` 1.1.0 does with `ecosystems`, `tasks` and `workflows` of `codebase.toml`. Each key is merged as above. A table directly under such a key that you wrote yourself, where the old version generated nothing (your own `[ecosystems.cargo]` or `[tasks.fmt]`), is yours: it is kept whole, nothing is added to it, and it is no conflict. The other tables of the key (a `[tasks.clippy]` you do not have) are added.

When the layer would have written such a table otherwise, the update says so, one line per table, after the line of its file:

```text
merged    codebase.toml (local + upstream, no conflict)
kept      tasks.fmt of codebase.toml: your table, the layer's was not applied
```

(A key that the new layers no longer patch and that you edited gets `kept <key> of <file>: yours, no layer patches it any more`.) The table is then recorded as yours in `.codebase/answers.toml`, under `[kept]` (`"codebase.toml" = ["tasks.fmt"]`), and every later update treats it the same way: a release that changes the layer's `fmt` keeps your table whole, is no conflict, and prints the `kept` line again (when the release changes nothing else in the file, that line is the only one for it). It stops being kept only when you delete the table: the next update, whatever the release changes, writes the layer's table in its place and drops it from `[kept]`. A table that is recorded and that you rewrote to equal the layer's stays recorded, and is not reported. `codebase update --status` lists the recorded tables, also when no update is pending (`kept      tasks.fmt of codebase.toml: your table, recorded in .codebase/answers.toml`), and `--status --json` gives them as `kept`, a list of `{"path", "key"}`; while an update is pending, the list is what the update will record once finished, and the text says `will be recorded`. A table the old version already generated (the layer's `[tasks.fmt]`, which you then edited) is not concerned: it is merged value by value, as any other key.

### An example: `rust` 1.3.0 and `base` 1.3.0

`rust` 1.3.0 turns its workflow `check` into a graph (`docs/run.md`, "A workflow as checks"): `steps` gains a last entry, a gate written as a table, and `clippy` and `test` lose their `outputs = ["/target/**"]`. From `rust` 1.2.0, with `base` 1.1.0 (the tests are `rust_layer_update` and `base_layer_update`):

```text
Updating 2 layers: base 1.1.0 → 1.3.0, rust 1.2.0 → 1.3.0
updated   .github/workflows/check.yml (no local changes)
merged    codebase.toml (local + upstream, no conflict)
```

- `steps` is one key: an array that holds a table is merged as any other value, as a whole. If you did not change it, it becomes the new one; if you did, the update reports `conflict  codebase.toml (key workflows.check.steps changed on both sides)`, your value stays in the file, and `codebase update --continue` keeps it (copy the gate into it if you want it).
- `outputs` that the layer generated are removed; an `outputs` you added to `[tasks.clippy]` is yours and is listed as `kept      tasks.clippy.outputs of codebase.toml: yours, no layer patches it any more`.
- `base` 1.2.0 changes the managed `.github/workflows/check.yml` of a repository that has the layer `rust`: the job gets `checks: write` and a step `codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github`. Without the layer `rust` the file does not change. A local change of the file is merged with it, or conflicts as in the scenario above.
- `base` 1.3.0 (MIS-0045) replaces the comment above `codebase check --strict` with a step `Install codebase`, with or without the layer `rust`. Its version follows the tag the layers are read at: a repository read from `gh:forgeron-sh/codebase//layers/base@v1.2.0` and updated to `@v1.3.0` installs the release `v1.3.0` (`docs/release.md`). From a `git:` or `path:` policy, which pins no release, the step fails and says what to answer (`codebase_install` in `.codebase/answers.toml`: `none`, or the command that installs `codebase`).
- `base` 1.4.0 (MIS-0059) pins `actions/checkout` of the managed `check.yml` by its commit (`@11bd719... # v4.2.2`), makes the install step read the two spellings of `sha256sum` and refuse a checksum file of more than one line, and names a bad tag in its error. `codebase update` does not warn about the install step: a repository whose layers are not read from `gh:forgeron-sh/codebase…@<tag>` (a `git:` or `path:` policy) and that keeps the default `codebase_install` gets a `check.yml` whose step `Install codebase` fails, so its CI is red until the layers are read from a release tag or `codebase_install` is answered (`none`, or the command). A line printed by `update` needs `crates/codebase/src/update.rs`, outside the contract of MIS-0059; this paragraph and the CHANGELOG of `base` say it.
- `base` 1.6.0 (MIS-0110) adds to the managed `check.yml` of a repository that has the layer `rust` a step `Install the Rust toolchain`, `run: rustup toolchain install`, after `codebase check --strict` and before `codebase run check` (rustup >= 1.28.0 installs the toolchain of `rust-toolchain.toml`, its components and its targets). `codebase run check` runs the tasks of each crate in parallel; on a fresh runner each `cargo` would install the toolchain at the same moment and the installs race on `~/.rustup/downloads`. Without the layer `rust` the file does not change. What the update does to a `check.yml` where you added a step by hand at that place (between `codebase check --strict` and the comment `# The workflow `check` of the layer `rust` as checks`), tested in `base_layer_update`:
  - no local change: `updated   .github/workflows/check.yml (no local changes)`, the step is added;
  - the same lines as the layer writes (the step and its comment): the merge is clean and the step stays once; the file is the one `codebase new` writes at 1.6.0, and the listing has no line for it;
  - another step (for instance `run: rustup show`): both sides added lines at the same place, so the update stops with `conflict  .github/workflows/check.yml (both changed lines N-M)` and exit `1`. The file holds both between markers: `<<<<<<< yours`, your step, `=======`, the step of the layer, `>>>>>>> upstream base@1.6.0`. Keep what you want of the two (a repository that keeps only the step of the layer drops its own; keeping both runs `rustup toolchain install` once and your step), remove the markers and run `codebase update --continue`, or undo with `codebase update --abort`. Nothing is lost silently: your step is in the file until you remove it.
  A line printed by `update` about a hand-patched `check.yml` needs `crates/codebase/src/update.rs`, outside the contract of MIS-0110: this paragraph and the CHANGELOG of `base` say it.

A workflow written only as strings is not reported as checks (`codebase run` has no step graph for it), so a repository that keeps such a `steps` after the update runs `codebase run check` as it always did: the added step of `check.yml` runs the workflow, writes nothing to the step summary, posts no check run, and says so on standard error (`codebase: --checks github posts nothing: ...`). Give the workflow a step written as a table, such as the gate above, to have the report.

### Resolve by hand, or undo

Edit the files, remove every marker, then:

```text
codebase update --continue
```

It refuses while a marker or a `.rej` or `.upstream` file is left, and while a file changed that the update does not allow. It then moves the repository to the new versions and runs `codebase check`; only a green check finishes the update. `codebase update --status [--json]` says what is left.

```text
codebase update --abort
```

puts back every path the update wrote, as it was at the commit the update started from, and removes `.codebase/update/`: the tree is byte-identical to what you committed. A file the update never touched is not restored: if you edited one since, `--abort` says `Not part of the update, left as they are` and lists it.

### Scenario 3: hand the conflicts to an agent

```text
codebase update --handoff
```

writes `.codebase/update/GUIDE.md` and, for each conflict, the three versions under `.codebase/update/conflicts/<path>/` (`base`, `yours`, `upstream`). Codebase never calls a model: give the guide to the agent you use. The guide lists the files the agent may edit, why upstream changed (the `CHANGELOG.md` of the layer), what your side changed, and how to finish. [`docs/handoff.md`](handoff.md) describes it. For the shop, the "Files to edit" block is:

```text
.github/workflows/check.yml
package.json
tsconfig.base.json
```

(`tsconfig.base.json` is listed because a migration wrote it: the agent may leave it as it is.) The agent resolves the two conflicts, keeping the local runner and the local script next to what upstream added, and runs `codebase update --continue`:

```text
✓ updated to base 1.7.0, ts 2.0.0, rust 1.3.0 · codebase check: conform
```

`.codebase/update/` is gone, the lock pins v2.0.0, and `codebase check-update` says `Up to date.` An agent that also edits a file the guide does not list (`README.md`), or that leaves a marker (`.github/workflows/check.yml:10`), is refused with exit `1` and the update stays pending: fix it, or `--abort`.

## Writing a new version of a layer

A layer is updated by the files it declares: `CHANGELOG.md` at its root (what the guide quotes), `migrations/v<X.Y.Z>/` for what rendering again cannot do, `[files."<path>"]` in `layer.toml` for ownership and patches. The change set of the shop (`tests/fixtures/update/shop-v2/`) is a worked example: a new question with a default, a new file, a changed `managed` file, a changed `regions` block, a `patch` of `package.json`, a `before` and an `after` migration, a new file in a kind template, and a `CHANGELOG.md` for each changed layer.
