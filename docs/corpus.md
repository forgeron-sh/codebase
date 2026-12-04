# The differential corpus: `cargo xtask corpus`

The task cache (`docs/cache.md`) is off by default and experimental. It becomes on by default only after the differential corpus has run clean for eight consecutive weeks (DEC-0064). This document is that corpus: the public repositories it replays, the harness that replays them, what it finds, the weekly job, and how the weeks of the soak are counted. It is `design/06` section 15, test strategy 3 (with and without the cache, byte for byte) and the superset check of test strategy 4 (`--affected` against what really changed): the only test that meets failure modes C1 (an undeclared input), C4 (a lockfile change missed), C9 (incomplete outputs) and C16 (`--affected` missing a change) on code nobody wrote for the test.

## The corpus

At least 15 public repositories under a permissive licence, chosen and justified in `research/corpus-repositories.md`: TypeScript or JavaScript with npm, Rust with Cargo, at least 3 with both, at least 3 with several projects that depend on each other. Each is a directory `tests/corpus/<name>/`:

```text
tests/corpus/<name>/
  corpus.toml              the pin
  overlay/codebase.toml    the contract written for the corpus (and any other file the overlay needs)
```

`corpus.toml`:

| Field | What it is |
| --- | --- |
| `name` | the name of the directory |
| `url` | the `https://` clone URL |
| `licence` | the SPDX expression of the licence at `start`: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, 0BSD, Unlicense or Zlib; an `OR` passes when one alternative does, an `AND` when every term does |
| `licence_files` | the files of the repository that state it; checked to be in `start` at every run |
| `ecosystems` | `npm`, `bun`, `cargo` |
| `several_projects` | `true` when the overlay has several projects with dependencies between them; checked against the workspace model (at least one edge) at every run |
| `workflow` | the workflow of the overlay that is replayed (`corpus`) |
| `start` | the pinned commit, a full id |
| `replay` and `commits` | the number of commits replayed after `start`, and their full ids, in order: the commits that follow `start` on the first-parent history of the default branch, listed, never computed at run time |
| `non_reproducible` | globs (from the root) of output files declared not reproducible: excluded from every comparison and named in the report |
| `why` | why the repository is there |

The overlay is copied over the checkout at every commit; nothing of the repository is vendored. Its contract is written for the corpus: tasks with real `inputs` and `outputs` for the build, the tests and the lint, as precise as the repository allows (a test task names the sources and tests it reads, not `**`, so that a commit that changes only documentation or CI is a hit, and an input the overlay forgot is a false hit the corpus shows), and a workflow `corpus`. The dependencies are installed by a task `install` (`npm ci`), `cache = false`, in a first step that the other steps need: `node_modules` is never an output. A Rust task builds into the target directory the harness gives (`CARGO_TARGET_DIR`), and a build copies its binary into the repository (`dist/`), which is the output the cache restores. Every Cargo task sets `CARGO_INCREMENTAL=0`: an incremental build of the same sources is not byte for byte the same binary from one run to the next (the first full run found fd's binary differing between two builds of one commit, a false hit on its next hit), and a task node-gyp builds sets `PYTHONHASHSEED=0`, because gyp writes its makefiles in the order of a Python set.

### The tools

A task uses the tools of the machine, never one the repository downloads for itself. In the weekly job they are:

| Tool | Version | From |
| --- | --- | --- |
| Node, with its npm | 22.23.5 (a 22 that strips TypeScript types by default, which markdown-it's tests need) | `actions/setup-node` |
| Rust (`rustc`, `cargo`, `rustfmt`) | 1.97.0 | `rustup` of the runner image, made its default by the job |
| `git`, `gcc`, `g++`, `make`, `python3`, `sh` | those of the image | GitHub's `ubuntu-24.04` runner image (node-gyp and the `cc` crate use them) |

The harness gives every run two variables: `CORPUS_PATH`, its own `PATH`, that a task puts in front of the PATH Codebase builds (`export PATH="$CORPUS_PATH:$PATH"`), and `CORPUS_TOOLS`, the versions of `node`, `npm`, `bun`, `rustc` and `cargo` found there. Every overlay passes the first (its value is not in the key) and hashes the second (`[env] hashed = ["CORPUS_TOOLS"]`), so the identity of the toolchain is in every key: a new Node or Rust is a new key, never a false hit. The overlays also pass the variables that point at a CA bundle (`NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, `CARGO_HTTP_CAINFO`, `GIT_SSL_CAINFO`), unset on the runner, so the corpus runs behind a proxy too; their values are not in the key.

### Adding a repository

1. Check C1 of MIS-0057: public, permissive licence (read its licence file at the commit you pin), a committed lockfile, no secret, service or GPU, a build that fits the weekly budget.
2. Make `tests/corpus/<name>/corpus.toml` with the commit you pin and the commits that follow it: `git rev-list --first-parent -n <replay+1> <tip> | tac` lists them, `start` first.
3. Write `overlay/codebase.toml`: copy an overlay of the same ecosystem, then name what each task really reads.
4. Add the repository to the table of `research/corpus-repositories.md`.
5. `cargo xtask corpus --check-manifests`, then `cargo xtask corpus --only <name>`: it must be clean before the change is merged. A false hit there is a bug of the overlay (an input it forgot) or of the cache: find which before you merge.

To move a repository forward, change `start` and `commits` together; to retire one, remove its directory and its line. Either resets nothing: the soak counts runs of the job, whatever the corpus holds.

## The harness

```text
cargo xtask corpus [--only <name>] [--commits <n>] [--report <file>] [--corpus <dir>] [--work <dir>] [--keep]
cargo xtask corpus --check-manifests [--corpus <dir>]
cargo xtask corpus --schema
```

`--only` replays one repository, `--commits <n>` the first `n` of its listed commits after `start`, `--report` writes the report as JSON, `--corpus` reads another corpus directory (`tests/corpus` by default; the harness's own tests use fixtures), `--work` is the directory it works in (`<temp>/codebase-corpus` by default, outside the repository), and `--keep` keeps a repository's work directory when it is done (it is removed otherwise). The `codebase` under test is `$CODEBASE_BIN`, or a debug build of the sources when that is not set. `--check-manifests` reads every `corpus.toml` without the network, checks it (full ids, as many as `replay`, a permissive licence and its files, an `https` URL, an overlay that is files and not a repository), runs `codebase check --contract` on each overlay, and checks the corpus as a whole (at least 15, at least 3 mixed, at least 3 with several projects); exit 0 when all is right, 1 otherwise. `--schema` prints the JSON schema of the report, committed as `tests/corpus/codebase-corpus-1.json`.

For each repository, in name order:

1. **Fetch.** `git clone --filter=blob:none --no-checkout` of the URL into the work directory, then `git fetch` of the listed ids that the clone lacks. Every id must resolve to itself, each listed commit must have the one before it as its first parent, and the licence files must be in `start`. Anything else stops the repository with an error.
2. **The replayed history.** For each commit, a local commit is made with `git commit-tree`: the tree of the commit with the files of the overlay added over it, the replay of the commit before as its only parent, a fixed author and date. So the replayed history is the repository's own, with the overlay in every commit, and `codebase plan --affected --base <previous>` sees the repository's changes only. Nothing of it is pushed.
3. **At each commit**, from a clean checkout of its replay (`git checkout --force` then `git clean -ffdx`: the files of the commit and nothing else, `node_modules` and build directories gone):
   - `codebase plan corpus --format json`, for the `outputs` of each task; after the first commit, `codebase plan corpus --affected --base <replay of the previous commit> --format json`, for the tasks it reports (those with `affected_by`);
   - `codebase run corpus --continue --plain --no-cache --json <file>`, then a snapshot of the output tree of every task;
   - at `start` only, a clean checkout and the same run again, to measure what is not reproducible;
   - a clean checkout, `codebase run corpus --continue --plain --cache --json <file>`, the same snapshot, and the comparison.
4. The work directory of the repository is measured, then removed.

The store of the cache is `CODEBASE_HOME` of the repository's work directory: empty at its first commit, kept across its commits, never shared with another repository. Cargo's target directory (`CARGO_TARGET_DIR`) is one per repository, outside the checkout, kept across its runs, so a run without the cache does not rebuild the dependencies every time; it is never an output. The logs and run documents of every run are in `logs/` of the work directory (`--keep` keeps them).

The harness runs `git` and `codebase` without any variable whose name holds `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD`, `CREDENTIAL` or `PRIVATE`, or ends with `_KEY` or `_KEY_ID`: no credential of the machine reaches third-party code, even where a task would pass it. The tasks themselves see only the strict environment of `codebase run` (`docs/run.md`).

**The snapshot** is read by the harness with its own matcher, never with Codebase's: for each task, every file, link and empty directory its `outputs` cover once the run has ended, read as `docs/cache.md` ("Outputs") says (from the project's directory, or the root for a pattern that starts with `/`; `*` and `?` in a component, `**` for any number; a pattern covers a path when it matches it or one of its parents), with the SHA-256 of each file's bytes, its executable bit, each link's target. The walk follows no link, never enters `.git`, and enters `node_modules` only when the literal start of the pattern goes through it. A pattern that starts with a wildcard is not walked (Codebase never caches such a task).

## The findings

| Finding | When | Fails the run |
| --- | --- | --- |
| **false hit** | a task that hit in the run with the cache and whose restored outputs or exit status differ from the run without the cache at the same commit; the report gives the repository, the commit, the task, its key, the first path that differs (or `(exit status)`) and what each side holds. The release blocker of `design/06` section 15 | yes |
| **missed affected** | a task whose outputs or exit status changed since the previous commit (by the two runs without the cache) that `codebase plan --affected --base <previous>` did not report (C16: `--affected` must be a superset of what really changed) | yes |
| **non-reproducible** | a path that two runs without the cache at `start` wrote differently, or a task whose exit status differed between them (`measured`), or a path `non_reproducible` covers (`declared`); excluded from every later comparison of the repository, and named | no |
| **hit rate** | hits over hits and misses, per repository and per commit, with the tasks that cannot be cached | no |
| outputs that differ without a hit | a task that ran in both runs at one commit and wrote different outputs outside the non-reproducible files: nothing was restored, so it is not a false hit; said for the triage (a non-reproducible file the first commit did not show) | no |
| tasks in one run only | a task of one run that the other does not have | no |
| tasks that did not end `ok` | the tasks of the run without the cache that failed or were skipped, per commit (`failed_tasks`): a repository whose install fails replays nothing and would otherwise look clean | no |

The report is printed as text (one line per repository, then each finding) and, with `--report`, written as a `codebase-corpus/1` document (schema `tests/corpus/codebase-corpus-1.json`): `codebase` (the version under test), `tools` (`CORPUS_TOOLS`), `repositories` (per repository: the projects and edges of its model, each commit with its two durations, its exit codes, its counts of tasks, failures, hits, misses, tasks that cannot be cached, affected and changed tasks, the hit rate, the non-reproducible files, the duration and the disk used, and an `error` when it could not be replayed to its end), `findings` and `totals`.

Exit codes: 0 when the corpus is clean; 1 when there is a false hit or a missed affected; 2 for a usage error, or when a repository could not be replayed (a fetch, a pin or a licence file that is wrong, a contract that does not load, a run that wrote no run document), which is not a clean week either. A task that fails in both runs is not a finding: the run compares what Codebase did, not whether the repository's tests pass.

## The weekly job

`.github/workflows/corpus.yml` runs every Monday at 04:23 UTC and on a manual dispatch, on GitHub's `ubuntu-24.04` runner, for at most 360 minutes (the owner's budget). It builds `codebase` and the harness from the commit in release mode, installs the tools above, runs `xtask corpus --report corpus.json`, adds the text to the job's summary and keeps the report as the artifact `corpus-report` for 90 days, whatever the result. It fails on a false hit, a missed affected or an error.

It runs third-party code, so it is closed: `permissions: contents: read` and nothing else, no secret and no token given to any step, a checkout that keeps no credential (`persist-credentials: false`), every action pinned by a full commit id, the repositories fetched by the commit ids of their `corpus.toml` only. `xtask/tests/corpus_workflow.rs` checks those lines of the file. `ci.yml` does not run the corpus: it runs the harness's own tests (`xtask/tests/corpus.rs` on the fixtures of `tests/fixtures/corpus/`, `corpus_manifests.rs`, `corpus_workflow.rs`) inside the workspace tests.

## The soak

The count of consecutive clean weeks is the run history of `corpus.yml` on `main`: a week is clean when the scheduled run of that week on `main` succeeded (no false hit, no missed affected, no error). The orchestrator records each week in the Log of INI-0004, from the job's result: the date, the run, clean or not, and the count.

- A failed run that is not a finding (a repository that could not be fetched, a runner that died, the timeout) does not count as clean: it is fixed and the job dispatched again on `main` the same week; the week is clean if that run is.
- A false hit or a missed affected in weeks 1 to 4 is a bug: it is fixed (in Codebase or in the overlay, whichever is wrong), and the count starts again at the next clean week.
- A false hit in weeks 5 to 8 resets the count to zero (DEC-0064 4).
- Two resets keep the cache opt-in and send the question back to the owner (`design/12` section 6, the kill criterion of INI-0004).
- After eight consecutive clean weeks, the mission that turns the cache on by default may be written; not before.

A false hit reported by a user before the gate counts as one found by the corpus (DEC-0064): it is a bug, and it resets the soak.

## Limits

- The corpus runs on Linux only: no Windows or macOS replay (out of scope of MIS-0057).
- `--affected` is compared with "what really changed" as the outputs and exit statuses of the runs without the cache show it. A task whose outputs are empty (a test) changes only when its exit status does, so a change it would have caught later is not seen.
- A non-reproducible file that the two runs at `start` did not show (a time that matches by chance) appears later as outputs that differ without a hit, or as a false hit on a hit. The report names the path; declare it in `non_reproducible` once it is understood.
- A flaky test that passes in one run and fails in the other at the same commit is a false hit when the other run is a hit. It is triaged like one: a flaky test belongs out of the overlay.
- The turbo and moon differential of `design/06` section 15 test 4 is not built: the superset check above stands for it.
