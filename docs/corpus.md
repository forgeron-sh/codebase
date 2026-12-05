# The differential corpus: `cargo xtask corpus`

The task cache (`docs/cache.md`) is on by default since MIS-0061 (DEC-0066, which superseded the eight-week soak of DEC-0064). The corpus keeps running every week: a false hit or a missed affected on it is a release blocker. This document is that corpus: the public repositories it replays, the harness that replays them, what it finds, the weekly job, and what a weekly run means. It is `design/06` section 15, test strategy 3 (with and without the cache, byte for byte) and the superset check of test strategy 4 (`--affected` against what really changed): the only test that meets failure modes C1 (an undeclared input), C4 (a lockfile change missed), C9 (incomplete outputs) and C16 (`--affected` missing a change) on code nobody wrote for the test.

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
| Node, with its npm | 22.23.5 (a 22 that strips TypeScript types by default, which markdown-it's tests need) | `actions/setup-node`, copied into the home of the user `corpus` |
| Rust (`rustc`, `cargo`, `rustfmt`) | 1.97.0 | installed for the user `corpus`, in its home, by the `rustup` of the runner image, and made its default |
| `git`, `gcc`, `g++`, `make`, `python3`, `sh` | those of the image | GitHub's `ubuntu-24.04` runner image (node-gyp and the `cc` crate use them) |

The harness gives every run two variables: `CORPUS_PATH`, its own `PATH`, that a task puts in front of the PATH Codebase builds (`export PATH="$CORPUS_PATH:$PATH"`), and `CORPUS_TOOLS`, the versions of `node`, `npm`, `bun`, `rustc` and `cargo` found there. Every overlay passes the first (its value is not in the key) and hashes the second (`[env] hashed = ["CORPUS_TOOLS"]`), so the identity of the toolchain is in every key: a new Node or Rust is a new key, never a false hit. The overlays also pass the variables that point at a CA bundle (`NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, `CARGO_HTTP_CAINFO`, `GIT_SSL_CAINFO`), unset on the runner, so the corpus runs behind a proxy too; their values are not in the key.

### Adding a repository

1. Check C1 of MIS-0057: public, permissive licence (read its licence file at the commit you pin), a committed lockfile, no secret, service or GPU, a build that fits the weekly budget.
2. Make `tests/corpus/<name>/corpus.toml` with the commit you pin and the commits that follow it: `git rev-list --first-parent -n <replay+1> <tip> | tac` lists them, `start` first.
3. Write `overlay/codebase.toml`: copy an overlay of the same ecosystem, then name what each task really reads.
4. Add the repository to the table of `research/corpus-repositories.md`.
5. `cargo xtask corpus --check-manifests`, then `cargo xtask corpus --only <name>`: it must be clean before the change is merged. A false hit there is a bug of the overlay (an input it forgot) or of the cache: find which before you merge.

To move a repository forward, change `start` and `commits` together; to retire one, remove its directory and its line. Either resets nothing: a weekly run replays whatever the corpus holds.

## The harness

```text
cargo xtask corpus [--only <name>] [--commits <n>] [--report <file>] [--corpus <dir>] [--work <dir>] [--keep]
cargo xtask corpus --check-manifests [--corpus <dir>]
cargo xtask corpus --schema
cargo xtask corpus --check-report <file>
```

`--only` replays one repository, `--commits <n>` the first `n` of its listed commits after `start`, `--report` writes the report as JSON, `--corpus` reads another corpus directory (`tests/corpus` by default; the harness's own tests use fixtures), `--work` is the directory it works in (`<temp>/codebase-corpus` by default, outside the repository), and `--keep` keeps a repository's work directory when it is done (it is removed otherwise). The `codebase` under test is `$CODEBASE_BIN`, or a debug build of the sources when that is not set. `--check-manifests` reads every `corpus.toml` without the network, checks it (full ids, as many as `replay`, a permissive licence and its files, an `https` URL, an overlay that is files and not a repository), runs `codebase check --contract` on each overlay, and checks the corpus as a whole (at least 15, at least 3 mixed, at least 3 with several projects); exit 0 when all is right, 1 otherwise. `--schema` prints the JSON schema of the report, committed as `tests/corpus/codebase-corpus-1.json`. `--check-report <file>` reads a report written by another run (the report job of the weekly job), refuses it unless the harness's own types read it (every field known, every required field there, `schema` `codebase-corpus/1`: what the committed schema says), and prints its text summary with the line of the soak, worked out again from the report's records (a report whose stated `soak` differs from that is refused); exit 0 when it reads, 2 otherwise, whatever the report found.

For each repository, in name order:

1. **Fetch.** `git clone --filter=blob:none --no-checkout` of the URL into the work directory, then `git fetch` of the listed ids that the clone lacks. Every id must resolve to itself, each listed commit must have the one before it as its first parent, and the licence files must be in `start`. Anything else stops the repository with an error.
2. **The replayed history.** For each commit, a local commit is made with `git commit-tree`: the tree of the commit with the files of the overlay added over it, the replay of the commit before as its only parent, a fixed author and date. So the replayed history is the repository's own, with the overlay in every commit, and `codebase plan --affected --base <previous>` sees the repository's changes only. Nothing of it is pushed.
3. **At each commit**, from a clean checkout of its replay (`git checkout --force` then `git clean -ffdx`: the files of the commit and nothing else, `node_modules` and build directories gone):
   - `codebase plan corpus --format json`, for the `outputs` of each task; after the first commit, `codebase plan corpus --affected --base <replay of the previous commit> --format json`, for the tasks it reports (those with `affected_by`);
   - `codebase run corpus --continue --plain --no-cache --json <file>`, then a snapshot of the output tree of every task;
   - at `start` only, a clean checkout and the same run again, to measure what is not reproducible;
   - at the last replayed commit (when it is not `start`), a clean checkout and the same run again, compared with the first (`non-reproducible-late`, below): what drifts only after a first change, as an incremental build kept across runs does, is not seen at `start`;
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
| **non-reproducible** | a path that two runs without the cache at `start` wrote differently, or a task whose exit status differed between them (`measured`), or a path `non_reproducible` covers (`declared`); excluded from every later comparison of the repository, named, and listed again at each commit where an output holds it (`excluded` of the commit) | no |
| **blind** | a task nothing of which was compared at a commit: every output path it has, in either run, is excluded as non-reproducible (an excluded path is its whole output, or matches every file of a task that hit), or its exit status is excluded and it has no other output. A false hit or a missed affected on it could not be seen. The commit's `result` is `blind` | no, but the week does not count |
| **non-reproducible-late** | a path that the run without the cache at the last commit and its rerun wrote differently, or a task that ended differently, outside what is already excluded (source `late`, with the commit). Not excluded: it is reported. The commit's `result` is `non_reproducible_late` | no, but the week does not count |
| **hit rate** | hits over hits and misses, per repository and per commit, with the tasks that cannot be cached | no |
| outputs that differ without a hit | a task that ran in both runs at one commit and wrote different outputs outside the non-reproducible files: nothing was restored, so it is not a false hit; said for the triage (a non-reproducible file the first commit did not show) | no |
| tasks in one run only | a task of one run that the other does not have | no |
| tasks that did not end `ok` | the tasks of the run without the cache that failed or were skipped, per commit (`failed_tasks`): a repository whose install fails replays nothing and would otherwise look clean | no |

The report is printed as text (one line per repository, then each finding) and, with `--report`, written as a `codebase-corpus/1` document (schema `tests/corpus/codebase-corpus-1.json`): `codebase` (the version under test), `tools` (`CORPUS_TOOLS`), `repositories` (per repository: the projects and edges of its model, each commit with its two durations, its exit codes, its counts of tasks, failures, hits, misses, tasks that cannot be cached, affected and changed tasks, the hit rate, the non-reproducible files, the duration and the disk used, and an `error` when it could not be replayed to its end), `findings`, `totals` and `soak`. MIS-0058 added, compatibly (each is optional, so a report written before still validates): per commit `excluded` (the output paths left out, with their task and source), `blind` (the blind tasks) and `result` (`clean`, `finding`, `blind`, `non_reproducible_late`); the source `late` of a non-reproducible path and its `commit`; `totals.blind` (blind commits) and `totals.non_reproducible_late`; and `soak`, `counts` with the `reasons` it does not. The text ends with `soak: week counted`, or `soak: week not counted: <reasons>`.

Exit codes: 0 when there is no finding and no error, a blind commit or a late non-reproducible output included (the week then does not count, and the text and the report say so); 1 when there is a false hit or a missed affected; 2 for a usage error, or when a repository could not be replayed (a fetch, a pin or a licence file that is wrong, a contract that does not load, a run that wrote no run document), which is not a clean week either. A task that fails in both runs is not a finding: the run compares what Codebase did, not whether the repository's tests pass.

## The weekly job

`.github/workflows/corpus.yml` runs every Monday at 04:23 UTC and on a manual dispatch, on GitHub's `ubuntu-24.04` runner, in two jobs.

- **`replay`**, at most 360 minutes (the owner's budget), builds `codebase` and the harness from the commit in release mode, then makes a Unix user `corpus` for the corpus (MIS-0058 fix round 1): no sudo, no group but its own, no `cron` or `at`, its own home `/home/corpus`. The harness, the `codebase` binary and `tests/corpus/` are copied into `/opt/corpus` (root's, read-only for it); Node and the Rust above are installed in its home. A step then **proves**, as that user, that it cannot run `sudo -n true`, that `id -nG corpus` is `corpus` only, that it cannot write any of the runner's file-command files (`$GITHUB_ENV`, `$GITHUB_PATH`, `$GITHUB_OUTPUT`, `$GITHUB_STATE`, `$GITHUB_STEP_SUMMARY`) nor create a file in their directory, in `$RUNNER_TEMP`, in the checkout or in `/opt/corpus`, and that it cannot read the environment of the runner's shell; the job fails if any of these succeeds. The replay runs as that user, through `sudo -u corpus -H /usr/bin/env -i`, with only `HOME`, a `PATH` of its own tools and the system's, `CODEBASE_BIN`, `CI`, `LANG` and the cargo retry settings: no `GITHUB_*` variable. It writes the report to `/home/corpus/out/corpus.json`, outside the checkout. Then, whatever the replay's result, a step kills every process of the user (`sudo pkill -KILL -u corpus`, again until `pgrep` finds none, or the job fails) and copies the report, read as that user, into `$RUNNER_TEMP/corpus-sealed/`, a directory of the runner (mode 0700) that user cannot write. The runner takes the SHA-256 of that copy as the job's output `sha256` (the seal), and hands the copy on as the artifact `corpus-report-unchecked` (one day). The job fails on a false hit, a missed affected or an error.
- **`report`**, which needs `replay` and runs whenever a seal was made, at most 30 minutes, runs nothing of the corpus: it builds the harness (`-p xtask`) from the commit, downloads the report, refuses it unless its bytes are the seal (`sha256sum --check --strict`, the seal itself checked to be 64 hex digits first) and the harness reads it (`--check-report`), adds its text to the job's summary, sets its output `counts` to `true` or `false` from the line of the soak, writes a warning `soak` when the week does not count, and keeps the report as the artifact `corpus-report` for 90 days.

Both run third-party code or sit next to it, so both are closed: `permissions: contents: read` on the workflow and on each job, nothing else, no secret and no token given to any step, a checkout that keeps no credential (`persist-credentials: false`), every action pinned by a full commit id, the repositories fetched by the commit ids of their `corpus.toml` only. The third-party code runs in `replay` only, and there only as the user `corpus`.

What this layout protects, and what it does not:

- **Protected: the steps of the runner.** The corpus cannot write the runner's file-command files, so it cannot set a variable (`LD_PRELOAD`, `BASH_ENV`), add a `PATH` entry (a fake `sha256sum`) or an output for a later step; it cannot write the checkout, `$RUNNER_TEMP` or `/opt/corpus`, nor read the environment of the runner's shell. The proof step checks each of these, the sudo and the groups on every run, before anything of the corpus runs. Other files of the runner are as safe as their modes: the corpus can write only what is writable by all.
- **Protected: the report after the replay.** When the seal is taken, no process of `corpus` is left (killed, then checked), and the report is a copy in a directory only the runner can write. So the seal is the report as the replay left it, and the `report` job keeps only a report with those bytes. Nothing of the corpus runs in `report`.
- **Not protected: the report during the replay.** The harness and the corpus run as the same user, `corpus`, so code of the corpus could rewrite the report, or what the harness reads, while the replay runs. The seal proves nothing about that. A corpus that wants to hide a false hit can; the corpus is fifteen repositories pinned by commit, and a forged report must still read as the harness's types (`--check-report`).
- **Not protected: the runner itself.** A way for the corpus user to become root (a kernel or `sudo` flaw) is out of scope: root on the runner can do anything the runner can. So is a compromise of GitHub's runner image or of a pinned action.
- **Not protected: the network.** The corpus fetches its dependencies (npm, crates.io) and can reach the network during the replay; it holds nothing secret to send (no token, and the environment of the runner is not readable to it).

`xtask/tests/corpus_workflow.rs` checks those lines of the file, for each job, and the layout: the two jobs; the report in the corpus user's home; the replay run through `sudo -u corpus -H /usr/bin/env -i`, once; the proof step before it (sudo, groups, file commands); the processes of `corpus` killed and checked between the replay and the seal; the seal taken from the runner's copy, without `sudo`; no `sudoers`, `usermod`, `gpasswd`, `adduser` or added group in `replay`; no `chmod`, `chown`, `chgrp`, `setfacl` or `install -m` from the proof step on but the two commands that make and close the sealed copy (`install -d -m 0700`, `chmod 0400` of the report); no `|| true`, `|| :` or `set +e`, no `continue-on-error`, and no `if:` but the three conditions of the layout anywhere in the file; the checks of `report`, which runs `xtask corpus` only as `--check-report` and sets `counts=true` and `counts=false` once each; and nothing of the corpus in `report`. These are line checks: they refuse the spellings named here and the review guards the meaning. The case rule on keys (`Uses:`, `PERMISSIONS:`) applies outside `env:` only: a variable under `env:` may be called `PATH`, `NAME`, `ID` or `RUN`. `ci.yml` does not run the corpus: it runs the harness's own tests (`xtask/tests/corpus.rs` on the fixtures of `tests/fixtures/corpus/`, `corpus_manifests.rs`, `corpus_workflow.rs`) inside the workspace tests.

## The weekly run

There is no week count any more (DEC-0066): the cache went on by default once the tests and a corpus run with no blind commit were green. The harness's report still says `soak: week counted` or `soak: week not counted: <reasons>` (the field keeps its name): it now reads "the corpus saw every task" or not. What a run of `corpus.yml` on `main` means:

- **Green and `soak: week counted`**: nothing to do. The orchestrator records the run in the Log of INI-0004.
- **A false hit or a missed affected** (the job fails with exit 1): a release blocker (DEC-0066 4). It is fixed (in Codebase or in the overlay, whichever is wrong) by the next mission run, and until that mission merges the default goes back to off if the owner asks. A false hit reported by a user is the same.
- **Green but `soak: week not counted`** (a `blind` commit or a `non-reproducible-late` output): the corpus could not see a task, or saw one change under it. It is triaged (an overlay that writes a time, two tasks of the overlay that race on the tree, a non-reproducible build to make reproducible) and the job dispatched again once it is fixed. A repository whose main output cannot be made reproducible is dropped from the corpus rather than left blind. MIS-0061 fixed the first one: `mdx .#format` ran `prettier --check` beside the package tests, which write and remove unformatted files in the tree, so its exit status depended on timing; the overlay now runs `format` in a step before the tests.
- **A failed run that is not a finding** (a repository that could not be fetched, a runner that died, the timeout): fixed, and the job dispatched again on `main`.

## Limits

- The corpus runs on Linux only: no Windows or macOS replay (out of scope of MIS-0057).
- `--affected` is compared with "what really changed" as the outputs and exit statuses of the runs without the cache show it. A task whose outputs are empty (a test) changes only when its exit status does, so a change it would have caught later is not seen.
- A non-reproducible file that the two runs at `start` did not show (a time that matches by chance) appears later as outputs that differ without a hit, or as a false hit on a hit. The report names the path; declare it in `non_reproducible` once it is understood.
- A flaky test that passes in one run and fails in the other at the same commit is a false hit when the other run is a hit. It is triaged like one: a flaky test belongs out of the overlay.
- The seal of the report is taken in the job that ran the corpus, by the runner, once every process of the user `corpus` is gone. It proves that the report kept is the one the replay left, not that the replay was honest: the harness runs as the same user as the corpus (see the weekly job above). Becoming root on the runner is out of scope.
- The turbo and moon differential of `design/06` section 15 test 4 is not built: the superset check above stands for it.
