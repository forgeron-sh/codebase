# 17. Git hooks and secret scanning

Written 2026-12-05. Proposal for INI-0013. It builds on `design/02` §3.11 (the `[hooks]` sketch), `design/06` (engine), `design/07` §7 (secrets) and the workflows of INI-0012 (DEC-0056 to DEC-0059). Choices are DEC-0067 to DEC-0069, accepted 2026-12-05. **[19](19-capabilities-and-engines.md) amends sections 4 and 7.2**: a hook step may be a capability provided by an engine, and `secrets` is a capability with gitleaks as its first engine. Facts about other tools were read on 2026-12-05; where a flag could not be confirmed it is marked **verify** and becomes a spike of the first mission that needs it.

## 1. What the existing tools do, and where they hurt

| Tool | How it hooks | Staged files | Strength | Weakness for us |
| --- | --- | --- | --- | --- |
| pre-commit (Python) | its own hook scripts in `.git/hooks`; if hooks exist, runs them too unless `--overwrite`; `uninstall` restores | stashes unstaged changes while hooks run | a huge catalogue of third-party hooks, each in its own managed environment | needs Python; a stash can surprise people with partial staging; first run builds environments; `SKIP=id` bypass |
| lefthook (Go) | one binary, `lefthook.yml`, `lefthook-local.yml` for personal overrides | `{staged_files}` placeholders, `glob`, `exclude`, `parallel`, `skip` | fast, polyglot, no runtime | no cache, no notion of affected projects, tools must be installed by someone else |
| husky (Node) | `core.hooksPath` to a directory of plain shell scripts, installed by the `prepare` npm script | none built in (lint-staged is the usual pair) | trivial, native git | Node only; no scoping, no cache; two tools for staged files |
| gitleaks (Go, MIT) | run as a hook by the managers above | `git` and `dir` and `stdin` commands; `detect` and `protect` deprecated since v8.19.0; a staged mode exists (**verify** the exact flags) | the reference rule set, baseline file, `gitleaks:allow` comment, allowlists | its README now says it is feature complete with security patches only, and that its author moved to Betterleaks |
| Betterleaks (Go) | same pattern | pure Go, drop-in for gitleaks flags and config; CEL validation; token-efficiency filter instead of entropy | the maintained direction of the same author | young; **verify** its licence and its staged mode before any default |
| trufflehog | same | verifies secrets against live APIs | detects live credentials | AGPL-3.0, refused in defaults (DEC-0033) |

Sources read: the READMEs of gitleaks, lefthook and husky, pre-commit.com, and the press on Betterleaks (Help Net Security, 2026-03-19). Two lessons shape the design. **Staged-only is where tools are wrong**: pre-commit's stash is correct but invasive, lefthook's file lists are cheap but run on the working tree. **Each tool re-implements scoping, parallelism and skipping** that Codebase's runner already has.

## 2. What Codebase already has that a hook needs

| Need | Exists | Where |
| --- | --- | --- |
| a model of the index, not the working tree | `check --staged`: "the model is the index", projects with a staged file only | `docs/cli.md`, MIS-0003 |
| a commit message check | `codebase commit-msg FILE`, Conventional Commits, scopes from projects | MIS-0003 |
| a graph of steps in parallel, gates, `matrix`, `when` | workflows | INI-0012, `docs/plan.md` |
| only what a change can reach | `run --affected --base <rev>` | MIS-0039, DEC-0055 |
| a result cache, on by default, and a stat cache so a warm run reads almost nothing | `docs/cache.md`, MIS-0067 (a warm run went from 6.4 s to 0.47 s) | DEC-0066 |
| tools installed, pinned and checked | `codebase.lock`, `codebase setup`, `registry/tools` | DEC-0018, DEC-0019 |
| one place machine resources are shared between worktrees | the resource broker | DEC-0023, replaces Forgeron's lock script |
| fix text, waivers with an expiry and an owner | rules | DEC-0017, DEC-0039 |
| the same report locally and in CI | step report, `--checks github` | DEC-0059, MIS-0062 |

What is missing is small: a dispatcher, an install that coexists, a way to hand a task the staged files, and a budget.

## 3. The design in one page

1. **A hook is a workflow with a hook context** (DEC-0067). `[hooks.pre-commit]` has the same `steps` as `[workflows.x]` (strings or tables with `needs`, `matrix`, `when`). The run is the runner's: same scheduler, same cache, same report. The context adds the event, the staged paths, the commit message file, the pushed refs.
2. **One dispatcher** in the git hooks directory per hook name, a tiny POSIX `sh` file that runs `codebase hook run <name> "$@"` (DEC-0068). Nothing else lives there. It is written by `codebase hooks install`, removed by `uninstall`, and named by a marker line with the version of Codebase that wrote it.
3. **Staged scope is explicit.** A step says what it sees: `scope = "staged"` (the file list of the index, as `{files}`), `"project"` (whole projects with a staged file, the default), or `"all"`.
4. **Hooks are feedback, CI is the gate.** Git cannot make a client hook mandatory (`--no-verify`, a fresh clone, an agent sandbox). So a hook may only run what CI also runs (a lint, 7 below) and the contract's `[ci] required_check` is where enforcement lives. A bypass is allowed, named and logged, never silent.
5. **A budget, measured.** Pre-commit: median under 1 s, 95th percentile under 5 s on a warm cache. Pre-push: bounded by `--affected` and the cache. `codebase hooks stats` shows the real numbers; a hook over its budget prints one line saying which step spent it.
6. **Never the network, never an install.** A hook does not download a tool and does not run `setup`. A missing tool or binary is `on_missing = "warn"` (pass with a loud line, default locally) or `"fail"`.
7. **The same text locally and in CI.** `codebase hooks run pre-commit --all-files` (or `--from <rev> --to <rev>`) runs the hook's steps over the whole tree or a range, so CI proves "the hook would pass" with no second definition.

## 4. The contract

The existing sketch (`pre-commit = ["codebase check --staged"]`, a list of command lines) is replaced; nothing shipped read it (`[hooks]` is parsed and not acted on, MIS-0001). Proposed:

```toml
[hooks]
install = "setup"        # "setup" | "manual" ; `codebase setup` installs the dispatcher on a developer machine, never when CI is set
on_missing = "warn"      # the binary or a pinned tool is not installed: "warn" (pass) | "fail"

[hooks.commit-msg]
steps = ["codebase:commit-msg"]

[hooks.pre-commit]
budget = "5s"
steps = [
  "codebase:check",                                   # check --staged
  { run = "secrets", scope = "staged" },              # 7.2
  { run = "fmt", scope = "staged", fix = "restage", when = "staged.any('**/*.rs')" },
]

[hooks.pre-push]
steps = ["check"]        # the workflow CI runs, planned with --affected --base <remote sha of the pushed ref>
```

A task opts in to file lists with a staged variant, so one task has one meaning everywhere:

```toml
[tasks.fmt]
for = "lang:rust"
run = "cargo fmt --all -- --check"
staged = { glob = "**/*.rs", run = "rustfmt --edition 2024 --check {files}" }
```

> **As built (MIS-0090, 2026-12-05).** The first mission ships the list form for `pre-commit` and `commit-msg` with two built-in steps, `codebase:check` and `codebase:commit-msg`, and `[hooks] on_missing`; the tables, `budget`, `scope`, `fix` and `when` below are MIS-0094 and MIS-0095. Any other entry is CBK-0116. `pre-push` is left as written until MIS-0095. `docs/hooks.md` is what runs.
>
> **As built (MIS-0094, 2026-12-05).** The table form, `scope`, `fix = "restage"`, the `staged` task variant and `when` names `hook` and `staged` are built (`docs/hooks.md`). The steps of an event run as one workflow through the planner and runner of `codebase run`; a file-wise task becomes the hidden command `codebase hook exec DIGEST` that runs the variant in a snapshot, so that the cache key holds the command with the digest of the staged content and the listed files of the working tree. A `fix = "restage"` step is never cached. `pre-push`, `budget`, `hooks stats` and `CODEBASE_SKIP` stay with MIS-0095.

- A step with `scope = "staged"` runs the task's `staged.run` once with the matching staged paths (split in chunks under the OS argument limit). A task with no `staged` variant runs whole-project for each project with a staged file.
- `when` gains the names `hook` (the event) and `staged` (`staged.any(glob)`, `staged.all(glob)`, `staged.count`), next to `ci`, `git`, `platform`, `affected` (DEC-0058). A name outside the API stays an error (CBK-0362).
- The cache key of a staged run is the command, the digests of the listed files and the toolchain, like any task (DEC-0060). Whether the list in `{files}` belongs to the key or only the digests do is a question for the mission that builds it (spike, 12).
- The `[hooks.*]` table is validated at load: an unknown event (CBK new), a step that names a task or workflow that does not exist, a hook step outside CI's workflow (7), a budget that is not a duration.

Events: v1 is `pre-commit`, `commit-msg`, `pre-push`. Later: `post-checkout`, `post-merge` and `post-rewrite` to run `codebase setup` when `codebase.lock` or a toolchain pin changed (F9), and `prepare-commit-msg` only if a use appears. Server-side hooks are out of scope.

## 5. Install, uninstall, coexistence

`codebase hooks install [--force] [--mode refuse|chain]`, `uninstall`, `status`, `doctor` (a check of `codebase doctor`).

- The hooks directory is `git rev-parse --git-path hooks`, which honours `core.hooksPath` and works in linked worktrees, where the directory is shared. The dispatcher does not depend on the worktree it was installed from.
- **Another tool's hook is found by its marker**, not guessed: pre-commit writes a generated-by line, lefthook and husky have recognisable scripts and husky sets `core.hooksPath` to `.husky/_`. `status` says which manager owns each hook.
- **Default is refuse**: if a hook file exists and is not Codebase's, install stops and says what is there and what to do. `--mode chain` moves it to `<name>.codebase-previous` and the dispatcher runs it after Codebase's steps, with the same arguments and stdin (pre-push reads refs from stdin: the dispatcher reads it once and feeds both). `--force` replaces it, keeping a backup.
- **`core.hooksPath` set by someone else** (husky) is never rewritten without `--force`; `status` offers `codebase hooks migrate`.
- `uninstall` restores what install moved and removes only files that carry the marker. A dispatcher that no longer matches its marker version is reported stale by `doctor` and refreshed by `install`.
- **Migration**: `codebase hooks import lefthook|husky|pre-commit` reads `lefthook.yml`, `.husky/*`, `.pre-commit-config.yaml` and prints a `[hooks]` and `[tasks]` draft; it writes nothing (importer family of INI-0005). Not in the first missions.
- Windows: the dispatcher is `sh`, which Git for Windows ships; husky and lefthook rely on the same. The dispatcher finds `codebase` on `PATH`, then at `$CODEBASE_HOME/bin`.

## 6. Staged-only, correctly

The three honest options, and the recommendation:

| Option | Behaviour | Problem |
| --- | --- | --- |
| stash unstaged changes (pre-commit) | tools see exactly the index | rewrites the working tree during the run; a crash or a Ctrl-C leaves a stash; merges and rebases need special cases |
| run on the working tree with the staged list (lefthook) | cheap | a partially staged file (`git add -p`) is checked in a state that is not what will be committed |
| **snapshot the index** | `git checkout-index` of the needed files into a temporary directory, tasks run there | costs a copy; whole-project tasks (a compile) need the whole tree and a build directory |

Recommendation: **file-wise steps (`scope = "staged"`) run on a snapshot of the staged blobs, whole-project steps run on the working tree**, and when the working tree differs from the index for a path a whole-project step reads, the hook says so in one line ("clippy saw 2 unstaged changes; the commit may differ"). `strict_index = true` in `[hooks.pre-commit]` makes whole-project steps use a full snapshot too (slower, exact). The working tree is never stashed or rewritten, which removes the failure class that makes people distrust pre-commit.

**Fixers.** `fix = "restage"` runs the formatter on the snapshot; if the file had no unstaged hunks, the fixed content is written to the working tree and re-added; if it had, the hook fails with the diff and the exact command instead of guessing. This is the safe form of lefthook's `stage_fixed`.

The index gives content digests for free (`git ls-files -s` lists blob ids), so the stat cache need not read an unchanged staged file. Git's blob id is not the SHA-256 of DEC-0022, so it can only be a hint that a file is unchanged since a recorded run, never the key (spike in the mission that builds the staged scope).

## 7. Same checks locally and in CI, and secrets

### 7.1 One definition

The hook steps are references to tasks and workflows of the contract, never new commands. `hooks-subset-of-ci` (a rule of the base layer, CBK new) reports a hook step that no `[ci] required_check` workflow reaches, so a developer who bypasses the hook cannot have shipped something CI would not have run, and a hook cannot quietly diverge. Pre-push runs the CI workflow itself (`check`) planned with `--affected --base <remote sha>`; with the cache on by default a push that follows a green commit run is mostly hits. CI runs `codebase hooks run pre-commit --from <base> --to <head>` as one step of the generated `check.yml`, which is the proof for a commit made with `--no-verify`.

### 7.2 Secret scanning

What is wanted: a commit with a key in it is stopped before it exists, a push is checked over its range, the repository is scanned in CI, and a reported finding has one way to be waived.

- **Three entry points, one tool**: the `secrets` task scans the files of the context. Staged: the snapshot of the index. Push: the commits of the pushed range. CI and `check --delegates`: the tree (`gitleaks dir` today, `layers/base/rules/no-secrets`). The commit message and the branch name are scanned too (a key pasted in a message is the same leak).
- **Engine behind a name, not a binary** (DEC-0069). The layer declares `secrets` as a tool slot: a pinned manifest in `registry/tools` (gitleaks now), with the three command lines as data. Swapping to Betterleaks, or to a stricter scanner a company requires, is a layer release and a lock change, not a Codebase release. Because gitleaks's README says it only receives security patches, DEC-0033's own revisit trigger ("gitleaks unmaintained") is close enough that the slot is worth its cost now.
- **Findings are redacted** (the existing `--redact`), never printed with the value, never written to the cache log, and a finding is never a cached success: `secrets` is `cache = false` for its report output but its *pass* may be cached by file digest (a file that passed unchanged passes). This distinction goes into the mission contract.
- **Waivers are Codebase's, not the tool's**: a finding is waived with the contract's `[[waiver]]` (id, owner, expiry, DEC-0017) naming the rule and the path or the fingerprint. An inline `gitleaks:allow` comment is accepted only when the contract allows it (`[secrets] inline_allow = false` by default), because it is invisible to review. A baseline file for adopting a repository with history is supported as data (`secrets.baseline`), expiring like a waiver.
- **A secret that already left the machine is a different problem**: pre-push can stop it, CI can see it, rotation is a human act. `codebase doctor` prints that line when a finding is in history, and nothing tries to rewrite history.
- **What is not built** (DEC-0033 stands): a scanner, a rule set of detectors, live verification of credentials. Cheap tripwires that are plain model rules (a PEM private key header, a `.env` file, a file named `id_rsa`) are hygiene rules (F3), kept because they work with no tool installed and say "not scanned" nowhere: they never claim to be a scanner.

## 8. Repository hygiene as rules (F3, F8)

The `pre-commit-hooks` repository is mostly checks of the model. Mapping, all L1 rules of the base layer unless noted, all fixable by text and all warnings until a date (the existing `becomes_error` practice):

| Check | Rule | New primitive |
| --- | --- | --- |
| large added file | `max-file-size` (default 500 KiB, per kind override) | `max_size` |
| merge conflict markers | `no-conflict-markers` | `forbids_content` over a regex, anchored on a line (`(?m)`) |
| private key | `no-private-key` | `forbids_content` |
| case-insensitive path collision | `no-case-collisions` | model-level, on the file list |
| symlink to outside the repository | `no-escaping-symlinks` | model-level |
| BOM, CRLF where `.gitattributes` says LF | `text-hygiene` | `forbids_content` |
| executable bit on a non-script | `exec-bit-matches` | model-level |
| commit on `main` | `protect-branch` | hook context only (not a content rule) |
| DCO `Signed-off-by` | `signed-off` | `commit-msg` option |
| trailing whitespace, end of file | not rules: the formatters do it, and a rule would double their job | none |

Built in MIS-0091 (base 1.5.0): `max-file-size`, `no-conflict-markers` and `no-private-key`, with the primitives `max_size` and `forbids_content` (`docs/rules.md`). The size is a fixed 500 KiB; a per kind override is a rule of the repository's own contract that reuses the id. The other rows are later missions.

## 9. Trust and bypass

- **Executing a repository's commands on `git commit` is a trust decision.** A cloned repository's `codebase.toml` can define tasks; the dispatcher exists only if the developer ran `install`, which prints the steps it will run. When the hook definitions change after a pull, the hook runs the new definition (it is the same trust as running `codebase run check` after a pull, which developers do); it prints once "the hook steps changed since you installed: `codebase hooks status`". A stricter mode, a recorded hash of the hook steps that must be re-approved with `codebase hooks trust`, is an open question (Q-H3): it is direnv's model, safe and annoying.
- **Bypass is named, not silent.** `git commit --no-verify` always works (git offers no way to stop it). `CODEBASE_SKIP=secrets,clippy` skips named steps for one command and appends a line to `.git/codebase/hook-log`; skipping `secrets` also prints a warning that CI will scan. `[hooks] skippable = [...]` lists what may be skipped; others print "not skippable here" and run, which only matters for people who want the friction.
- **Agents.** Hooks are non-interactive, never prompt, exit non-zero with the fix text first, and `--json` gives the findings. An agent runs the same hook a human does; a repository that wants agents unrestricted by it says so in AGENTS.md, not in a flag (`CODEBASE_SKIP` is visible in a transcript).
- **The dispatcher is not a privilege**: it runs with the user's rights, takes no secret, passes the git environment through and builds the task environment like `codebase run` (strict env, DEC-0062).

## 10. Speed budget

The user feels a pre-commit above about one second and drops a pre-push above about thirty. The budget is made of: process start of `codebase` (to measure; it loads and merges the contract), the plan, the snapshot, the steps. Levers, in order of use: stat cache so unchanged staged files cost nothing, `scope = "staged"` and `when` to skip steps, parallel steps (the graph), the cache for whole-project steps, and last a daemon (DEC-0021, not built). **Spike S1 of the first mission measures the empty hook** (dispatcher, load, plan, no step) on this repository and on the corpus; if it is over 300 ms, the contract-load path is the first thing optimised, before any feature.

## 11. Non-goals

A catalogue of third-party hook repositories (pre-commit's strength): the answer is a pinned tool in `[toolchain.tools]` and a three-line task, which is auditable and cached. Per-user personal hook config (lefthook-local): a developer who wants it uses `core.hooksPath` of their own; `CODEBASE_SKIP` covers the rest. Server-side hooks. Rewriting a developer's working tree.

## 12. Risks and the questions that follow

| Risk | Mitigation |
| --- | --- |
| a slow hook is disabled by the team | budget, `hooks stats`, a spike before features |
| partial staging gives a wrong green | snapshot for file-wise steps, a visible line for whole-project ones |
| the dispatcher breaks a developer's existing setup | refuse by default, backup, `uninstall` restores |
| a repository runs hostile commands at commit | install is explicit and prints the steps; Q-H3 |
| the secrets engine goes unmaintained | the slot, DEC-0069 |
| a false sense of safety from client hooks | DEC-0067: CI is the gate, `hooks-subset-of-ci` |

### Open questions for the owner (answered 2026-12-05: the recommended option of each, by the owner's delegation)

1. **Q-H1 Staged scope** (answered: snapshot for file-wise steps): snapshot of the index for file-wise steps and working tree for whole-project steps (recommended), or the working tree everywhere (simpler, wrong on partial staging), or a pre-commit style stash (exact, invasive).
2. **Q-H2 Secrets engine** (answered: gitleaks behind the slot, Betterleaks spike): wrap gitleaks now behind a swappable slot and evaluate Betterleaks in a spike (recommended), or go to Betterleaks directly, or add a small built-in tripwire set only. Needs: Betterleaks licence and staged mode, checked.
3. **Q-H3 Trust** (answered: run changed hooks, with the notice): run hook steps as soon as installed even when a pull changed them (recommended, same trust as `codebase run`), or re-approve changed hooks with `hooks trust`.
4. **Q-H4 Install trigger** (answered: `codebase setup` installs): `codebase setup` installs the dispatcher on a developer machine (recommended, one command to remember), or only the explicit `hooks install`.
5. **Q-H5 First consumer** (answered: this repository first): dogfood on this repository first (it has no hooks today), then Forgeron, which has `lefthook.yml`, `commitlint.config.js` and `scripts/pre-push.sh` to delete (`design/02` §4). Confirm the order.
6. **Q-H6 Hygiene defaults** (answered: yes): file-size limit 500 KiB and warnings until 2027-03-01 like the other base rules?
