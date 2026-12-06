+++
id = "MIS-0039"
title = "`plan --affected` and `run --affected`: the tasks a change can reach, never fewer, from git subprocesses"
delivery = "DLV-0004"
status = "done"
depends_on = []
decided = ["DEC-0046", "DEC-0055", "DEC-0039"]
touches = ["crates/codebase-plan/", "crates/codebase-vcs/", "crates/codebase-model/src/path.rs", "crates/codebase/src/main.rs", "crates/codebase/src/plan.rs", "crates/codebase/src/run/", "crates/codebase/src/check.rs", "crates/codebase/src/workspace.rs", "crates/codebase/src/extends.rs", "crates/codebase/src/affected.rs", "crates/codebase/tests/", "tests/fixtures/plan/", "tests/expect/plan/", "schema/codebase-plan-1.json", "docs/plan.md", "docs/run.md", "docs/cli.md", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase plan <target>... --affected --base <rev>` and `codebase run <target>... --affected --base <rev>` keep, of the tasks the targets select, those that the change from `<rev>` to the working tree can reach (`design/06` section 9), and plan or run them with the tasks they need. The change is read with `git` subprocesses (DEC-0046); a shallow clone that lacks what the comparison needs is an error with a code, never "nothing changed" and never a silent "everything changed"; the set of affected tasks is always a superset of the tasks whose inputs, definition or needed tasks really changed, never a subset (DEC-0055). The JSON of `plan` says what was compared, what changed and why each task is there, byte for byte the same on every run and every system.

## Why

Sharding (INI-0006) and the Action need `--affected`, and no initiative's outcome had it (DEC-0055, D5 of the INI-0006 preparation study, R00 of its section 3.2). DEC-0055 puts it first in INI-0004 and lets it start before the corpus of 15 repositories, because it touches neither the cache key, nor the record, nor the restore. Built now on declared inputs and path diffs, it is correct without a cache: a task that is reported affected runs, a task that is not reported could not have changed.

## Constraints

### A1. What changed

- The changed paths are, with `M = git merge-base <rev> HEAD`, the union of: the paths that differ between `M` and `HEAD` (`git diff --name-only --no-renames -z M HEAD`: a rename is its old and its new path), the paths that differ between `HEAD` and the index, between the index and the working tree, and the untracked files that are not ignored (as `codebase-vcs::dirty_paths` sees them, with `-z`). A mode change is a change. Paths are relative to the root of the repository, `/` separated, sorted by bytes, each once.
- The working tree is always included: `codebase run` runs what is on disk, so a change that is not committed must count (a deliberate departure from `design/06` section 9's opt-in `--include-uncommitted`, which would give a subset of what the run sees; DEC-0055 "never a subset" wins). There is no `--include-uncommitted` flag; `--base` is the only new option besides `--affected`. `--affected` without `--base`, and `--base` without `--affected`, are usage errors (exit 2). `<rev>` is anything `git rev-parse --verify <rev>^{commit}` accepts (a sha, a branch, `origin/main`, a tag).
- Every `git` call is in `codebase-vcs` (the only crate that starts `git`, DEC-0046), through its `git()` helper with the same machine-independent configuration; `-z` everywhere a path is printed. No `gix`, no new dependency.

### A2. Shallow clones and bad revisions (DEC-0039 codes, the `07xx` range of `design/10` section 4, free today)

- **CBK-0701** (the code `design/06` section 9 names): the repository is shallow (`git rev-parse --is-shallow-repository`, or the `shallow` file, whichever the coder finds reliable on git 2.25 and later) and either `<rev>` is not present or `git merge-base` finds no common ancestor because the history is cut. The message says which of the two, and the fix names `fetch-depth: 0` (GitHub Actions) and `git fetch --unshallow` (or fetching `<rev>` with enough depth). Exit 4 (the environment, as `plan` already uses it for "no git, not a repository"). Never a fallback to "every task".
- **CBK-0702**: `<rev>` is not a commit of a repository that is not shallow (a typo, a branch never fetched). Exit 2 (usage), the message quotes `<rev>` with control characters escaped as `docs/plan.md` does.
- **CBK-0703**: a full repository where `<rev>` and `HEAD` have no common ancestor (unrelated histories). Exit 4.
- Further codes, if the coder needs some, from CBK-0704 on. Each code is described once in `docs/plan.md` (what, why, fix, docs, where: DEC-0039). The existing check that every code appears once in `docs/plan.md` covers them.

### A3. Which tasks are affected (the rules, each a superset rule)

A task of the plan at `HEAD` is affected when any of these holds. The reasons are recorded (A5).

1. **inputs**: a changed path matches one of its `inputs`. An entry is a glob relative to the project's directory, or to the root when it starts with `/` (`design/06` section 8), matched with `codebase_model::path::glob_matches` or an extension of it inside `codebase-model` limited to what the syntax needs. An exclusion `!pattern` is ignored (it can only remove paths, so ignoring it gives a superset; the merge already drops some, `docs/plan.md` "Limits"). An entry the matcher does not support (`^:outputs`, `@file:` sets, `{a,b}`, `[..]`, anything else it cannot read) makes the task affected by **any** changed path, with its own reason.
2. **no inputs**: a task with no `inputs` is affected by any changed path (it may read anything; `design/06` section 4: no inputs, no cache).
3. **project and dependency files**: a changed path is a manifest of the task's project, or a lockfile of an ecosystem of the project (whole-file: no pruning of lockfile entries, which is the cache key's business, `design/06` section 4.1, INI-0004), or belongs to a project the task's project depends on, directly or not, through the project edges of the model (manifests and `depends_on`: the polyglot edges of `design/06` section 9). A path belongs to the deepest project whose directory contains it.
4. **global**: a changed path is `codebase.lock`, a manifest of `tools/`, or an environment file of `[env] files` or of the task's `env.files`; or `[env]` or `[toolchain]` of the merged contract differ between `M` and `HEAD`. A change of `codebase.lock` that only touches its `[[layer]]` entries is covered by rule 6 instead, if the coder can tell them apart cheaply; otherwise it stays global.
5. **definition**: the resolved task (every field of `docs/plan.md` "Resolved tasks" but `provenance` and `defined`, `needs` as resolved task ids) differs between the plan of `M` and the plan of `HEAD`, or the task does not exist at `M`. The contract and the workspace model at `M` are read without a checkout, through `codebase-vcs` (`git cat-file`/`ls-tree`, a `FileSource` over a commit's tree), and resolved by `codebase_plan::resolve` exactly as at `HEAD`.
6. **everything**: when the plan of `M` cannot be computed (its contract or a layer of `extends` invalid or absent, a plan error at `M`), or when `extends` or the `[[layer]]` entries of `codebase.lock` differ between `M` and `HEAD` (the layer fragments at `M` would need the layers at their old pins, which may need the network), every task is affected, with that reason. When they are the same, the fragments of `HEAD` are the fragments of `M` (the lock pins each layer by the hash of its content, DEC-0015). No network is ever reached by `--affected`.
7. **needs**: a task it needs, directly or not, is affected (the dependants of an affected task are affected).

A task the targets select is a **root** when it is affected. The plan of `--affected` is the closure of the roots over `needs`, in the order of `docs/plan.md`: a task needed by a root and not affected itself is still planned (there is no cache yet: its outputs must be made), marked as not affected. No root: an empty plan, exit 0. A built-in step of a workflow (`codebase:check`) is affected when at least one path changed.

The rules are in the pure crate `codebase-plan` (a function from the two repositories and the changed paths to the affected set and its reasons; no I/O, no process); the binary gathers the changed paths and the repository at `M` through `codebase-vcs`. `codebase-plan` does not depend on `codebase-vcs` (the bans of `deny.toml` stay as they are).

### A4. `plan` and `run`

- `codebase plan ... --affected --base <rev> [--format text|json]` prints the plan of A3. Without `--affected`, the output of every existing command and test is unchanged, byte for byte.
- `codebase run ... --affected --base <rev>` runs the plan of A3 with everything `docs/run.md` says (order, slots, environment, failures, summary), the analysis done before any task starts. An empty plan prints the summary of no task and exits 0. The exit codes of `plan` and `run` gain only those of A2.

### A5. The JSON

`codebase-plan/1` gets additive, optional fields, absent without `--affected` (as MIS-0033 added `workflow_steps` and `builtins`), so that every existing golden and consumer is unchanged; `schema/codebase-plan-1.json` is regenerated (not edited by hand) and the existing schema test keeps it equal:

- top level `affected`: `base` (as given), `merge_base` (the full sha of `M`), `head` (the full sha of `HEAD`), `changed` (the changed paths, sorted by bytes), and `everything` (the reason of rule 6, absent when it did not apply);
- each task: `affected_by`, a non-empty array of reasons, absent for a task planned only because a root needs it. A reason is `{ "kind": ..., ... }` with `kind` among `input`, `unsupported-input`, `no-inputs`, `manifest`, `lockfile`, `dependency-project`, `global`, `definition`, `needs`, `everything`, and a `path` (the first matching changed path in byte order, plus `count`, the number of changed paths behind that reason) or a `task` (for `needs`: the first affected task it needs, by the order of the plan) or an `entry` (for `unsupported-input`: the entry as written). Sorted by `kind`, one reason per kind.

The text format is the plan's, preceded by one line `affected since <merge_base> (<base>): <n> changed paths`, each affected task followed by its first reason. Both formats are deterministic: the same repository state gives the same bytes on Linux, macOS and Windows (no absolute path, no time, LF only).

### A6. Common

- Rules of `AGENTS.md`: no `unsafe`, no `unwrap`/`expect`/`panic`/indexing in library code, no new third-party dependency (no `proptest`: the generated graphs of M3 come from a small seeded generator written in the test, with fixed seeds, as other tests of the workspace do), no change to `deny.toml`'s bans.
- Not touched: the cache key, the action record, the restore path, `codebase-store`, `codebase-run`'s state machine (the binary hands it a smaller plan; if `codebase-run` itself must change, that is a Stop when).
- CI portability lessons of MIS-0025 to MIS-0036: tests that build git repositories in temporary directories only (with `user.name`, `user.email`, `commit.gpgsign=false`, `core.autocrlf=false` set per repository, never the machine's configuration), short paths, no `#!/bin/sh`, goldens with LF only and no absolute path or sha (shas are replaced by placeholders in the goldens, or the commits are made with fixed dates and authors so that they are stable: the coder chooses and says which), no helper unused on a platform under `-D warnings`. A shallow clone in a test is made with `git clone --depth 1 file://<dir>` (a plain path ignores `--depth`). `cargo fmt --all` before every push. CI runs only on pull requests: push, then say so; the orchestrator opens the PR.

## Spikes

None. The git commands are old and stable interfaces (DEC-0046 measured `ls-files` and `cat-file`; `diff`, `merge-base`, `rev-parse` and `ls-tree` are of the same age).

## Out of scope

The cache key and the cache (INI-0004's next missions), pruning lockfile entries (`design/06` section 4.1), `^:outputs` and `@file:` resolved precisely (they make a task affected by any change here), `include_ignored`, `--head <rev>` (the head is always `HEAD` and the working tree), sharding and `--shards` (INI-0006), the differential corpus against turbo and moon (`design/06` section 15, test 4), C16 on real repositories (the corpus, a precondition of the cache gate, not of this mission: DEC-0055), environment values (`[env] hashed` values come from the environment, not from git: a change of a value is not seen, and `docs/plan.md` says so).

## Context

`design/06` sections 2, 3, 4 (what the key holds, as the list of what can change a task), 8 (inputs), 9 (affected), 15 (C16, test strategy 3 and 4); `design/10` section 4 (codes); DEC-0046, DEC-0055, DEC-0039, DEC-0015 (layers pinned by content); `docs/plan.md`, `docs/run.md`, `docs/cli.md`; `crates/codebase-plan/src/lib.rs`, `resolve.rs`, `graph.rs`, `types.rs`, `tests/`; `crates/codebase-vcs/src/lib.rs` (`git()`, `GitSource`), `status.rs`, `worktree.rs`; `crates/codebase-model/src/path.rs` (`glob_matches`), `source.rs` (`FileSource`); `crates/codebase/src/plan.rs` (`build`), `run/mod.rs`, `check.rs` (`load_contract_with_fragments`), `extends.rs`, `workspace.rs` (`load_model`), `main.rs`; NB-0035 to NB-0058 where they concern the plan.

## Milestones and acceptance checks

Each check is written first and fails before the code (a test that cannot fail is shown failing by a temporary mutation, named in the report).

| Id | Result | Check |
| --- | --- | --- |
| J1 | the `affected` goldens | `cargo nextest run -p codebase-plan --test affected` and `-p codebase --test affected_cli`: fixture repositories `tests/fixtures/plan/affected-*` turned into git repositories with two or more commits by the test; for each case `codebase plan <targets> --affected --base <rev> --format json` and `--format text` equal `tests/expect/plan/affected-*.{json,txt}` byte for byte. The cases cover at least: a change matched by a project-relative input and one by a `/` root input; a change matching no input of a task that has inputs (not affected); a task with no inputs; an unsupported entry (`^:outputs`); a manifest change; a lockfile change; a change in a dependency project reaching a dependant through `depends_on` with no task `needs`; a dependant through `needs` (reason `needs`); a definition change in `codebase.toml` only (a new `run`, a new task, an override); a change of a `[[layer]]` pin (`everything`); `codebase.lock` tools and `tools/` (global); an uncommitted, an unstaged and an untracked change; a rename (both paths); a base that is a branch name; a target that is a workflow; no change at all (empty plan, exit 0); and `codebase run --affected` on one case running exactly the planned tasks (the summary's lines). The JSON validates against `schema/codebase-plan-1.json`, equal to the generated one; the plan without `--affected` is unchanged for every existing golden. |
| J2 | the shallow clone and revision errors | in `affected_cli`: a `--depth 1` clone (`file://`) asked for a `--base` it does not have: exit 4, CBK-0701, the fix names `fetch-depth: 0` and `git fetch --unshallow`, nothing run (`run --affected` starts no task, shown by a task that would write a file); a shallow clone that has both tips but not their merge base (a branch fetched with `--depth 1`): CBK-0701 too; the same base after `git fetch --unshallow`: exit 0 and the expected plan; an unknown revision in a full clone: CBK-0702, exit 2; unrelated histories: CBK-0703, exit 4; `--affected` without `--base` and `--base` without `--affected`: exit 2. Each code appears once in `docs/plan.md`. |
| J3 | a superset of what really changed, on generated graphs | `cargo nextest run -p codebase-plan --test affected_property`: at least 2,000 cases from fixed seeds (and the seed printed on failure), each a generated repository (projects, project edges, tasks with `for`, overrides, inputs of every supported and unsupported form, `needs` of the four forms, lockfiles, `tools/`, `[env] files`) at a base state and a head state given as path-to-bytes maps, the head made from the base by random edits (files added, removed, renamed, edited; tasks, overrides and needs added, removed or changed). Property: for every task of the head plan **not** reported affected, an independent oracle written in the test from the two maps (not from the changed-path list, and not with the crate's matcher) finds its resolved definition identical at base, every file its inputs could match identical in both maps, its project's manifests, its ecosystem lockfiles, the files of the projects it depends on and the global files identical, and every task it needs unaffected; and the affected set is a subset of the plan without `--affected` (the differential against "everything"). Also: a head equal to the base gives no affected task, and a head where every file changed gives every task. The report shows the property failing under at least three temporary mutations (rule 7 removed, `!` exclusions honoured, a task with no inputs not affected), and passing again. A smaller end-to-end version, at least 30 generated repositories committed with real `git` in `affected_cli`, compares the binary's JSON with the pure function's result. |
| J4 | docs, nothing else changed | `docs/plan.md` gets a section "Affected tasks" (A1 to A5 in words, the codes, the limits: no pruning, unsupported inputs and no-input tasks affected by any change, environment values not seen, the working tree always included and why), `docs/run.md` the `--affected --base` options and that the needed tasks run too, `docs/cli.md` the options; the `--help` of both commands names them. `cargo nextest run --workspace --locked`, clippy (`-D warnings`), `cargo fmt --all --check`, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` clean; CI green on the three systems. |

## Stop when

- Deciding whether a task is affected by the semantics of `design/06` sections 8 and 9 turns out to need the cache key (input digests, the toolchain identity, `dep_keys`) or to touch the record or the restore path: DEC-0055 allowed this mission only because it touches none of them.
- The plan at the merge base cannot be built without a checkout of that commit, or without the network (a layer that is not pinned by content in `codebase.lock`).
- `codebase-plan` would need to depend on `codebase-vcs`, or on I/O, or `deny.toml`'s bans would need to change beyond a wrapper line of the kind MIS-0025 added.
- A field of `codebase-plan/1` that exists today must change its meaning or shape (only additive optional fields are allowed), or an existing golden of `plan` or `run` must change.
- `codebase-run`'s scheduler must change to run a reduced plan.
- A case of J3 shows a missed task that the rules of A3 cannot express without a new rule: record the case (seed, repository) in the Log and ask; do not add a rule that is not in this contract.

## Questions this contract leaves to the coder's reading of the code

Answer each in the Log, choosing the most conservative reading that works cleanly (the owner's standing instruction):

1. Where the head's workspace and contract come from when the working tree differs from the index: `codebase plan` reads `codebase.toml` from disk and the model from the index (`GitSource`). The changed paths include the working tree in any case; say whether the head plan should read the working tree for its definition diff, and if it does not, why rule 1 to 4 still cover the difference.
2. How the repository at `M` is read: a new `FileSource` over a commit tree in `codebase-vcs` (`ls-tree -r -z` and one `cat-file --batch`), or reuse of `GitSource`'s reader; and how `load_contract_with_fragments` and `load_model` are given text and a source that are not the disk's without a second implementation of either.
3. How `^name` and `selector#name` needs at `M` compare with those at `HEAD` in rule 5 (resolved ids, sorted), and whether a project whose path changed is a removed and a new project (it should be: every task of the new path is affected by rule 5).
4. Which files are lockfiles, by ecosystem, from what `codebase-ecosystems` already knows; if it is not known cheaply, every lockfile name the ecosystems read counts for every project of that ecosystem.
5. Whether the shallow detection needs `--is-shallow-repository` (git 2.15) or the `shallow` file, and the oldest git the CI images have.
6. Whether goldens hold real commit shas (fixed author, committer and dates) or placeholders.
7. Which crate holds the codes CBK-0701 to 0703 (`codebase-plan`'s `codes.rs`, or the binary), so that the existing "every code once in `docs/plan.md`" check sees them.
8. The cost on a large graph: the analysis adds two `git` calls, one tree listing, the blobs of the contract and the manifests at `M`, and a second resolve. Measure it on the largest fixture of MIS-0025's timing (10,000 tasks) and report it; no budget is set by this contract.

## Log

- 2026-12-03, orchestrator: contract written (DEC-0055: the first mission of INI-0004, before the corpus, as it touches neither the key, nor the record, nor the restore).
- 2026-12-03, coder: took over a first coder session killed by a container restart (no commit, the code uncommitted, no test, `schema/codebase-plan-1.json` truncated to zero bytes); worked on the local branch `worktree-agent-ac579a1b7760bc149` from 462d24b, nothing pushed, no pull request (launch instruction). No spike. Commits by milestone, tests first: ed4184e (J1 tests), 3217f70 (J2 tests), c89f60e (code of J1 and J2: one function holds both), 3b96d80 (J3 tests, no bug found), 0dd5eb9 (J4 test), a3f758a (J4 docs). The pure J1 test `crates/codebase-plan/tests/affected.rs` is in the code commit: it names the new API and cannot compile alone. MIS-0025's codes check in `plan_cli.rs` now reads two ranges (CBK-0517 on, CBK-0701 on). Local: fmt, clippy `-D warnings`, nextest 1217 passed / 9 skipped, deny, lint-selftest, shop --check. CI not run. J3: 2,000 cases (seeds 0 to 2,651), three mutations caught (rule 7 removed, `!` honoured, no-input task spared). Answers: (1) head contract from disk, model from the index, as `plan`; rule 3 sees unstaged manifests by path. (2) `GitSource::at_commit` (`ls-tree -r -z` and the `cat-file --batch` reader); `check::contract_of` and `extends::merge_fragments` factored out, no second loader. (3) needs compared as resolved ids; a moved project is new ids, rule 5. (4) lockfile names listed in `codebase-plan` per ecosystem, by file name anywhere. (5) `--is-shallow-repository` (git 2.15); local git 2.43, CI images not checked. (6) placeholders `<merge-base>`, `<head>` after checking the real ids. (7) `codebase-plan` `codes.rs`, plus CBK-0704 (a change that cannot be read, exit 4). (8) 10,000 tasks, release: plan 0.25-0.35 s, with `--affected` 0.66-0.80 s. Not met: "`--help` names them" is in the source only, the binary has no clap `help` feature (outside `touches`). No stop condition met. The harness refused the coder writing `work/runs/MIS-0039/report.md`: its text is in the coder's reply. Status `review`.
- 2026-12-03, coder, fix round 1 (`work/runs/MIS-0039/fix-round-1.md`): B1 fixed by re-rooting. The changed paths are relative to the workspace (`git rev-parse --show-prefix`), and a path outside it starts with `../`, which only the no-input and unsupported-input tasks reach. Untracked files are listed for the whole repository (`:/`) and `diff.relative` is forced off. `GitSource::at_commit` reads only the files under the workspace. Commits: 2ee0137 (tests, failing before the fix), 8e64a75 (fix), d6a3831 (docs: the limits now name submodules, skip-worktree and ignored files). The usage-error test asserts clap's message, and the codes check asserts CBK-0517 first. Local Linux: fmt, clippy, nextest 1221 passed / 9 skipped. CI not run. Status stays `review`.
- 2026-12-03, reviewer (fresh, light lane, `work/runs/MIS-0039/review.md`): one blocking finding (B1, a workspace in a subdirectory of the git repository missed tasks) and one contract defect (B2, the `--help` line of J4: the binary is built without clap's `help` feature, `Cargo.toml` is outside `touches`). B1 fixed by the resumed coder (`fix-round-1.md`, commits 2ee0137 and 8e64a75, test first). B2 settled by the orchestrator under the owner's delegation: the help strings in `main.rs` are the deliverable.
- 2026-12-03, orchestrator: done, CI on Linux pending at the merge. Not verified: a workspace directory whose name contains a newline. Candidates in NB-0060.
