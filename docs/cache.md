# The task key, the local cache and `codebase explain hash`

The key of a task is a SHA-256 over everything that decides what the task produces (DEC-0060, `design/06` section 4). Two runs with the same key may share their result; a run whose key differs must not. This document is the key as `key_schema = 1` fixes it, and the command that prints it. With the cache turned on (below), `codebase run` computes the key of each task when the task is ready and stores or restores its result by it; with the cache off, which is the default, nothing reads a key, every task runs every time (`docs/run.md`), and `codebase plan` prints what it printed. The cache is experimental (DEC-0064): the keys `explain hash` prints are the keys the cache uses, and a change of them is a new `key_schema`.

## `codebase explain hash <target>... [--platform <id>] [--affected --base <rev>] [--format text|json]`

Prints, for each task of the plan of the targets (`docs/plan.md`), its key, every component of the key with the digest of its bytes, the files the inputs selected, and what the key leaves out. It runs nothing, stores nothing and writes nothing. Targets, `--affected` and `--base` are those of `codebase plan`; with `--affected` the keys are those of the tasks the change reaches and of the tasks they need.

`--platform <id>` is the platform the keys are made for (the machine's by default). It is a component of the key, and the `matrix` and `when` of the steps see it. Every other component is the same on every system, so the JSON of `--platform linux-x64-gnu` is byte for byte the same on Linux, macOS and Windows for the same repository: the files of the repository are read as `git` lists them, never followed through a link, with the executable bit of the index on Windows.

A key is computed from the files as they are when the command runs. The key of a task that needs another is made from the key of the other, so a file a needed task would generate, and that is not there yet, is not read: the real key is computed when the task is ready, after what it needs has run (DEC-0060 7). The report says so under "not in the key" ("files its needs generate").

`--format json` is `codebase-key/1`, described by `schema/codebase-key-1.json`, which is generated from the types the command prints. Its lists are sorted and nothing in it depends on the machine; the text form also names the variables of the allowlist of the strict environment that are set here, which the JSON leaves out for that reason. No value of a variable is ever printed: a `hashed` variable is its digest, a `pass` variable only its name (`value not hashed`).

Exit codes: 0 printed (a task with no key is printed with its reason, it is not an error); 1 a plan error (a cycle, a task or a project that does not exist, a target that selects nothing); 2 `codebase.toml` is invalid, a usage error, or `--base` names no commit (CBK-0702); 4 no `git`, not a repository, a tool of the contract that is not installed, a shallow clone without the base (CBK-0701).

## What the key holds

The components, in the order of the preimage:

| Component | What it is |
| --- | --- |
| `platform` | the platform id |
| `task` | the project path, the task name and, for an instance of a step with a `matrix`, its axes and values, sorted |
| `command` | the words of a `run` after Codebase's parser (the `NAME=value` words and each process of a `&&` chain), or the shell id (`sh`, `cmd` for a Windows platform) and the text of a `script` |
| `cwd` | the directory the task runs in, relative to the root |
| `toolchain` | the identity digest of `codebase-identity/1` for the platform: the tools of the lock, with the archive each lock entry names, and the native files (`docs/exec.md`) |
| `env_hashed` | each variable of `hashed` of `[env]` and of the task, and each `CODEBASE_MATRIX_<AXIS>` Codebase sets, with the SHA-256 of its value; a name that is not set is encoded as unset, which is not the same as set and empty |
| `env_pass_names` | the names of `pass`, without their values; a name that is also in `hashed` is hashed |
| `env_files` | path and digest of each environment file, in the order they are applied (the last file that sets a variable wins, so the order is part of the meaning) |
| `inputs` | for each file the inputs select: its path, its executable bit and the digest of its bytes |
| `input_symlinks` | for each selected symbolic link: its path and its target as written; the target is never followed |
| `dep_keys` | the id and key of each task it `needs`, sorted by id |
| `dep_projects` | for each project its project depends on, directly or not, through the project edges of the model (those `--affected` reads): its path and the digest of the list (path, executable bit, digest) of every file the project owns, links by their target |
| `manifests` | path and digest of each manifest of its project |
| `lockfiles` | path and digest of each whole lockfile of the ecosystems of its project, found by file name wherever it is (the names `--affected` reads) |
| `global` | path and digest of `codebase.lock` and of every manifest of `tools/` |
| `outputs_decl` | the declared output globs, sorted |
| `options` | `network` (`none`, `any`, or not stated) and `protected` |
| `engine` | only for a task an engine made (`docs/capabilities.md`, MIS-0098), after `options`: the capability, the engine, the mode (`check`), the SHA-256 of the engine file as the merge of the layers left it (a change of `run`, `parse`, `selects` or `certified` is a miss) the SHA-256 of the canonical JSON of the settings of the capability for the project (`settings`, `native` and the bytes of `native_file`; of nothing when there are none) and, when the adapter names a config renderer (`[config] render`, `docs/capabilities.md`), the SHA-256 of the bytes it rendered. A change of a setting, of `native`, of the bytes of `native_file` or of what the renderer makes of the same settings is a miss. The digest of the config is written only when there is one: the key of a task whose engine has no renderer is what it was. The version of the tool is not asked of the tool: it is in `toolchain`. A task with no engine has no such component: its preimage, and so its key, is what it always was |

The files are those `git` lists as tracked, or untracked and not ignored (`design/06` section 8); a tracked file that is gone from the disk is not there. A submodule is listed as one path, and schema 1 does not read its commit, so it cannot be part of a key: see "A task with no key". An input entry is read with the matcher of `--affected` (`input_pattern` of `codebase-plan`): a path relative to the project, `/` for the root, `*`, `**`, `?`, and `!` for an exclusion; an entry that names a directory selects the files under it. The same code decides what a change reaches and what a key reads.

## What the key leaves out

Printed under "not in the key" for every task: the values of `pass`; the variables of the allowlist of the strict environment (`TERM`, `HOME` and the like); `timeout`; `retries`; `resources`; `reports`; the absolute path of the repository; the user; the time (the mtime of a file never changes a key); the files a task's needs generate, which are not there when the keys are printed.

To make a variable part of the key, declare it in `hashed`, for example `hashed = ["LANG"]` in `[env]` or in the task's `env`. A name in `pass` reaches the task, and a change of its value does not change the key: that is what `pass` means (DEC-0062).

## The local cache of `codebase run`

The cache is **on by default** (DEC-0066, MIS-0061). It keeps, on this machine, the result of a task under its key, and when a later run asks for the same key it does not start the task: it puts the recorded outputs back and replays the recorded logs. Two worktrees of one repository, and two repositories with the same task, share it, because the store is the machine's (DEC-0061). It was shipped off by default and checked by a differential corpus first (`docs/corpus.md`: public repositories replayed with and without the cache, byte for byte); that corpus still runs every week, and a false hit or a missed affected on it is a release blocker (DEC-0066 4).

### Turning it off

Four ways, from the narrowest:

- **One task**: `cache = false` on the task in `codebase.toml` (or a layer). The task always runs; its `cache.reason` says `the task says \`cache = false\``.
- **One run**: `codebase run <target>... --no-cache`. `--cache` turns it on for one run even where the machine configuration turns it off; both together are a usage error (exit 2). A flag decides alone: the configuration file is not read for it.
- **This machine**: `[cache] enabled = false` in `$CODEBASE_HOME/config.toml` keeps it off for every run without `--cache`. With neither flag and no `enabled` in the file (or no file), it is on. The file is the one `[resources]` is read from (`docs/resources.md`), with one reader. A file that has a `[cache]` table and holds a value this version does not read is CBK-0537, exit 2, as for a class. A file with no `[cache]` table that is not understood is left to the classes: a run that uses no class does not read it, as before.
- **This repository**: `[cache] enabled = false` in `codebase.toml`, or in a layer it extends, turns it off for every run of the repository, `--cache` included. A run with `--cache` then says once `codebase: the task cache is off: the contract of this repository says \`[cache] enabled = false\` (docs/cache.md)`. A repository can only turn the cache off: `enabled = true` in a contract or a layer is CBK-0613 (exit 2, found by `codebase check` and every command that loads the contract), and no other key is read in that table. So a repository never decides that a machine caches, and a machine whose user turned the cache off stays off whatever the repository says.

`--observe` also runs every task for real, the cache neither read nor written (DEC-0063 5). A home of the store that cannot be found (no `CODEBASE_HOME` and no home directory) leaves the cache off for the run, which says so once on standard error and goes on; a store that cannot be used is CBK-0605, the run goes on without the cache.

`max_size = "10GiB"` in the `[cache]` table of the machine configuration is the limit of the store (digits and a unit, in double quotes: `B`, `KB`, `MB`, `GB`, `TB`, `KiB`, `MiB`, `GiB`, `TiB`; default 10 GiB). It is read by `cache gc`, by the collection at the end of a run and by `cache stats` (below).

When it is on, `codebase run` prints `codebase: the task cache is on (docs/cache.md; --no-cache turns it off)` once on standard error, at the start.

### A remote level

With a `[remote]` table in the machine's `config.toml`, a local miss asks a REAPI cache server before the task runs, and a task that ran and was stored is uploaded from a trusted ref: `docs/remote-cache.md`. What the remote gives goes through the local store and its checks, so a restore never reads the remote directly; `--no-remote` leaves it out for a run, and a run with no `[remote]` table is as it was.

### On a hosted runner

A hosted runner starts with an empty store, so the cache hits in CI only if the home is kept between jobs. The GitHub Action restores `$CODEBASE_HOME/cache` and saves it on a push to the default branch only, so that a pull request cannot poison it: see "The Action" in `docs/ci.md`.

### The store

`$CODEBASE_HOME/cache/` (`$CODEBASE_HOME` is the one of `docs/store.md`; a home that is not absolute is CBK-0493):

| Path | What it holds |
| --- | --- |
| `cas/sha256/<2>/<hash>` | a blob: the bytes of an output file, of a log, or of the one empty tree a recorded empty directory names; named by its digest |
| `ac/sha256/<2>/<key>` | the record of a key: an `ActionResult` of the format of DEC-0054 (REAPI), read back by the types of `codebase-cache`; its `stdout_digest` and `stderr_digest` name the logs, its `output_files`, `output_symlinks` and `output_directories` the outputs |
| `last/<name>` | for each task of each worktree (the name is a digest of the root and the task id), the key of the last record it stored, kept for the collection of the store (MIS-0056) |
| `tmp/` | the temporary names of the writes, renamed when complete |
| `.locks/store.lock` | the lock of the store |

Every path is built from a digest or a fixed name, never from a name of the repository. The directories the store makes are 0700 and its blobs 0400 on Unix, whatever the umask (an older directory keeps the mode it had). The store is the owner's, but it is not secret: logs and output files are stored verbatim and replayed, so a printed secret (the value of a variable a task echoes, a token in a file it writes) lives in the store, in the home of the user, until the store is cleaned, and is replayed on every hit, even after the value changed. A blob is written under a temporary name, synced and renamed; the record is written last, after every blob it names, so that no reader sees a record whose blob is missing, and a process killed at any point leaves only temporary names and blobs no record names. A blob is checked against its digest while it is copied back, and a record or blob that is missing or does not match is removed and the task runs (CBK-0606). A run holds the lock of the store shared from its first read to its last write (`std` file locking, as `docs/resources.md` does for classes), so a future collection can take it exclusively. A run that waits more than 2 seconds for that lock says so once on stderr (`codebase: waiting for the task cache store`), and gives up after ten minutes (CBK-0605).

### What a hit does

For a task that is ready, in this order:

1. The key is computed from the files as they are now, after what the task needs has run (DEC-0060 7).
2. The record is read. No record: a miss, the task runs.
3. The record is checked **before anything is touched**: every path is relative and plain, is covered by the `outputs` of the task as written now (a record can only write where the contract says the task writes), is not inside another recorded file or link, and every link points inside the project; every blob (the two logs, the trees, and the bytes of each file) is read and matches its digest. A record that fails is refused and the task runs, with the working tree as it was: CBK-0607 for what it names, CBK-0606 for a blob that is missing or does not match, and in both cases the record is removed, and so is the blob that failed.
4. The recorded directories are made and each file is written beside its place under a temporary name, copied from the store and verified while it is copied, with the permissions the umask leaves of 0644 (an owner-only file stays owner-only) and the executable bit where it is recorded, never a setuid or world-writable bit. A failure up to here takes back what was made and changes nothing else. Then the files the `outputs` match are deleted (a stale file does not survive: DEC-0063 1; a link is removed, never what it points to), the files are renamed to their names and the links are made. A failure in that last step (a rename the system refuses) cannot give the deleted files back: the temporary names are removed and the task runs.
5. The logs are replayed through the same reader as a real run's, with the same prefix, escaping and cuts, and the task ends `ok` with 0 attempts: no process, no `started` or `ended` event, no job slot and no slot of a resource class (a class held by another process does not delay a hit). The summary says `cached` and the report says `successful in <time> (cached)`; the time is the clock's, spent restoring.

The run JSON (`codebase-run/1`) gives each task `cache`: `status` (`hit`, `miss`, `uncacheable` or `off`), `key` (hex, when there is one) and `reason` (when the task ran and was not stored, or was not cacheable). The field is there when the cache is on.

### What a run stores

On a miss the task runs from a clean tree: the paths its `outputs` cover are deleted before it starts, so that what is stored is what the task wrote, exactly the tree a hit restores, and not a file an older build left, which a record would ship to every other worktree as an output of a key that does not describe it. This is a difference from a run without the cache (DEC-0063 asked for none, the owner decided otherwise for the review of MIS-0055): a tool that keeps its own state in its outputs (an incremental build) starts from nothing for a task that is cached, which is the price of a key that describes its outputs. A task that must keep that state says `cache = false`, or keeps the state outside its `outputs`. A task that is not run with the cache is unchanged. When it ends `ok` on its first attempt, and none of the cases below holds, its outputs, its two logs and the record are stored. The key is computed again after the run and must equal the first (C7): a task that changed an input while it ran is not stored.

### What is never cached, and why

Each case says why in `cache.reason`, stores no record, and is not a hit on the next run.

| Case | Status | Why |
| --- | --- | --- |
| `codebase:check` and the other built-in steps | `uncacheable` | they read the repository and the machine, not declared inputs |
| `cache = false` on the task | `uncacheable` | the contract says so |
| `persistent = true` | `uncacheable` | it does not end (`cache.reason`: a persistent task is never cached) |
| `interactive = true` | `uncacheable` | it owns the terminal and its output is never captured (`cache.reason`: an interactive task is never cached); a task that needs it, and a task it needs, are cached as before |
| a task that needs a persistent task | `uncacheable` | its result depends on a running service that its key does not see (`cache.reason`: the task needs a persistent task) |
| outputs that start with a wildcard, start inside `.git`, inside a nested git repository or inside the cache store | `uncacheable` | a hit would delete files it does not own, the history of the repository, work that git cannot give back, or the store it is reading |
| outputs that cover a tracked file, an input of the task, or the whole project or repository (`**`, `/**`) | `uncacheable` | a restore and the clean start delete what the outputs cover: a file git tracks, a file the key reads and a whole project are never deleted by the cache |
| outputs that overlap another task's of the same run | `uncacheable` | a restore of one would delete what the other made |
| a task with no key (CBK-0600 to CBK-0604) | `uncacheable` | schema 1 never guesses an input |
| an output pattern that cannot be read (`^:outputs`, `@file:`, braces, brackets, a backslash, a `..` after a glob) | `uncacheable` | the same matcher as the observer reads (`docs/observe.md`) |
| a task that failed, timed out, or passed only on a retry (flaky) | `miss` | a failure or an unstable result is not a result to reuse; failures are never cached |
| a run interrupted by Ctrl-C | `miss` | the task did not end by itself |
| an input changed during the run (C7) | `miss` | the key of the run is not the key of what it made |
| outputs over the bounds of a record: 100 000 entries or 4 GiB, or a log over 64 MiB | `miss` | CBK-0609 |
| outputs that could not be read or a write of the store that failed | `miss` | CBK-0608 |
| `--observe` | `off` | the observer needs every task to run (`docs/observe.md`); the line `codebase: --observe runs every task for real: the task cache is not read or written` is said once |
| a store that cannot be used | `off` | CBK-0605; the run goes on without the cache |

### Outputs

The `outputs` of a task are read with the matcher of `docs/observe.md` (`covers`: a pattern matches a path or one of its parents), from the project directory, or from the start of the pattern for a pattern that begins with `/`. Only the directories the patterns start in are walked, and no link is followed. One rule decides what is theirs, for the capture of a miss, the clean start before a miss and the removal of stale files before a hit: a path with a component named `.git` (at any depth; `.GIT`, `.git ` and `.git.` are the same name, as is `GIT~1`, because a file system may treat them so, whatever this one does), a directory named `node_modules` at any depth (never walked, unless the literal start of a pattern goes through it, as `/packages/a/node_modules/.cache/**` does), a path inside the cache store directory, and a path inside a nested git repository (a directory below the root of the repository that holds its own `.git`, such as a vendored checkout with uncommitted work) are never walked, deleted, captured or restored, and a record that names one is refused (CBK-0607). A pattern that starts in such a place, or in the store, makes the task `uncacheable` with that reason; a pattern that merely covers such directories on its way (`dist/**` over a nested repository) skips them.

What a pattern may start with: **an `outputs` pattern must start with a literal directory** (`dist/**`, `target/**`, `build/**/*.js`, `/shared/out/**`). A pattern whose first component has a wildcard (`**/*.js`, `*.txt`, `.*`, `*`, `**/node_modules/**`) is `uncacheable` with the reason "outputs must start with a literal directory", because a hit and the clean start would delete every untracked or git-ignored file it matches anywhere in the repository (an `.env.js`, a `secret.js`). Every rule is judged on one form, the pattern resolved against the repository (`.`, `..`, `//` and a leading `/` gone), the same one that is walked: `dist/../*.txt`, `./dist/../*.txt` and `.//*.txt` start with a wildcard and are refused like `*.txt`, and a pattern that climbs above the repository stays unreadable. A literal directory that is the project itself (`/packages/a/*.txt`, `/packages/a/**/*.js`) is allowed and deletes the git-ignored files it matches, outside `node_modules`: name a build directory (`dist/**`) in `outputs`. **A wildcard in a later component deletes too**: a literal first directory is not a promise that the cache deletes only the files it made. `/packages/*/dist/**` and `/packages/**/*.js` delete every untracked or git-ignored file the pattern matches in every directory the wildcard names (the `dist` of every project, every `.js` under `packages`), outside `node_modules`, on a miss and on every hit. Name one build directory in `outputs` (`dist/**`). A task whose project directory has a glob character in any component of its path (`*`, `?`, `[`, `]`, `{`, `}`, `\`, or a component that starts with `!`, `^` or `@`) is `uncacheable` with the reason "the directory of the project has glob characters in its name": the name would be read as a pattern and name other directories; nothing is walked, deleted or restored. A literal file at the project root (`/.env`, `out.txt`) is allowed, and the cache deletes and restores it: do not name a file you keep by hand. A pattern that covers a tracked file, an input of the task or the whole project is `uncacheable` too (below).

The temporary names of a restore (`.codebase-restore-<pid>-<n>`) are never captured; a process killed during a restore can leave some, and the next restore, and `sweep`, remove those older than ten minutes in the output directories, whoever made them, and the clean start and the stale removal remove those the outputs cover. A link is stored as a link when its target is relative and stays inside that region; any other link, a file that is neither a file nor a link nor a directory, a name that is not valid UTF-8, or a path with a `:` or a `\` is CBK-0608, so the task is not stored. An empty directory is stored as an empty directory. Links are restored on Unix only: on Windows a record that holds one is refused (CBK-0607) and the task runs.

### Why a task missed: `--summarize`

`codebase run <target>... --summarize` adds, after the summary, one line for each task that missed or was not stored, in plan order, and nothing for a hit:

```
cache  packages/sdk#build  miss: input packages/sdk/src/index.ts changed (9c1e… → 41ab…)
cache  packages/sdk#test  miss: no earlier record
cache  packages/web#build  miss: hashed variable CI_MODE changed (3f0a… → 77d1…); not stored: the task failed
cache  packages/web#lint  not cached: the task says `cache = false`
```

The line compares the key of the task with the key of the last record of the same task in this worktree (`last/<name>` of the store, whether it was stored or hit there; the record names the preimage of its key, so the two keys are compared component by component, in the order of "What the key holds", from the store alone, without reading old files). The first component that differs is named: for inputs, the first path (in path order) that was added, removed or changed, with the two digests cut to 12 digits; a symbolic link, a variable that is `hashed`, a `pass` name, an environment file, a needed task, a dependency project, a manifest, a lockfile, `codebase.lock`, an output glob, `network` and the other components say what changed. A value is never printed: a `hashed` variable is its name and the two digests. No earlier record (the first run of the task here, a record gone, a `last` entry or a preimage that is missing, unreadable or does not match: never an error) is said `no earlier record`. After `; not stored:` comes the reason of "What is never cached", and a task that is never cached says `not cached:` and why. The same text is `cache.miss` of the task in the run JSON, with or without `--summarize`, whenever the cache is on. `--summarize` with the cache off is a usage error (exit 2) that says who turned it off (`--no-cache`, the machine configuration, the contract of the repository, no home), and so is `--summarize --no-cache`.

### What the store holds: `cache stats`

`codebase cache stats [--format text|json]` prints the size of the store (records, blobs, bytes, against the limit) and, over the last 30 days, the runs with the cache on, their hits, misses and tasks that cannot be cached, and the bytes restored and stored, in total and for each worktree. It writes nothing and makes no store: a home with no store says so (the JSON form has zeros). It takes the store lock shared, so a collection is not in the middle of what it counts.

Each run with the cache on writes, at its end, one file `stats/<run id>.json` (`codebase-cache-run/1`: the run id, the time, the digest of the root path of the worktree and the name of its directory, the three counts and the two byte counts), under a temporary name, synced and renamed, so a run killed on the way leaves none. A run with the cache off, or that stops before the cache is opened (a plan error), writes none. The files are read with every field checked and no link followed; one that is not what a run writes (garbage, a link, a directory, an unknown field, another schema, a name that is not its run id, over 64 KiB) is counted, skipped and said (`2 counter files could not be read and were skipped`), never fatal. Files older than 90 days are removed by the collection. The only path in a counter file is the name of the directory of the worktree; the root is a digest, so that a file shared in a report says nothing of the machine.

`--format json` is `codebase-cache-stats/1`, with the schema generated from the types (`schema/codebase-cache-stats-1.json`): `store` (`records`, `blobs`, `bytes`, `limit_bytes`), `runs` (`runs`, `hits`, `misses`, `uncacheable`, `bytes_restored`, `bytes_stored`), `worktrees` (the same by `worktree` digest and `name`, by name), `window_days` and `unreadable`. The hits of a worktree on records another worktree stored are in its `hits`: that is what the store being the machine's is for.

### Keeping the store small: `cache gc`

`codebase cache gc [--max <size>]` collects the store (DEC-0061 6). The limit is `--max` (digits and a unit as for `max_size`, or `0`), else `[cache] max_size`, else 10 GiB. It takes the store lock **exclusively**, waiting up to ten minutes for the runs that hold it shared and saying so after two seconds (CBK-0610 after ten minutes), and then:

1. lists the records, newest use first: the modification time of a record is its last use, which a hit sets and a store sets (a record read for `cache verify` or `cache stats` is not a use);
2. keeps records, newest first, while they and the blobs they reach fit the limit, counting a blob once however many records reach it, and stops at the first record that does not fit (so a record is never kept over an older one);
3. removes the other records, **records first**: a record is removed before any blob it names, so that a collection stopped at any point (`kill -9`, a full disk, a power cut) leaves at worst blobs no record names, and never a record whose blob is gone;
4. then removes every blob no kept record reaches, and the `last/` entries whose record is gone, the counter files older than 90 days and the temporary names older than one hour (a write in progress is younger).

It prints what it removed and what is left (`removed 12 records, 31 blobs, 4.2 MB`, `kept ...`, `that is 9.9 GiB of a limit of 10.0 GiB`), and `--max 0` empties the store. Exit 0 when done, also when there is no store (nothing is made); 1 when a name could not be removed (a directory of the store its owner cannot write: the rest is still collected); 2 for a bad `--max` or a `[cache]` that is not understood (CBK-0537); 4 when the store cannot be used or the lock is not had (CBK-0605, CBK-0610). It never follows a link: a link in the store is removed as a link, a store directory that is itself a link is refused, and it touches nothing outside `cache/`, and nothing of `cache/releases/` (the answers of the sources of versions), `.locks/`, `$CODEBASE_HOME/config.toml`, a worktree or its `.git`. It does not need the lock of a run to be released between records: a run holds the lock shared from its first read to its last write, so a collection cannot start in the middle of a restore and cannot remove a blob a restore is copying.

**At the end of a run** with the cache on that stored something, when the store is over its limit, the run collects as `cache gc` does if it can take the exclusive lock **without waiting**; if another process holds the store, the collection is skipped, with no line, and the next run or `cache gc` does it. It happens after the last task, so no task's duration counts it; when it removed something the run says so on standard error. A run that stored nothing does not look at the store: a store left over a lowered `max_size` by runs that only hit is not collected until a run stores a record, or until `cache gc` is run.

### Checking a record: `cache verify`

`codebase cache verify [--sample <n>] [<target>...] [--fix]` re-runs tasks without the cache and checks that they make what their record says (`design/06` §15 C6). The tasks are those of the targets (every task the contract names when none is given) that have a key now and a record in the store that passes the checks of a hit; they are taken **in the order of their keys**, `--sample` of them (default 10), so that two verifications of the same store pick the same tasks. A record that cannot be used is skipped with a line, never removed by `verify` (the collection does it).

Each task is re-run in a **temporary copy of the working tree**, never in the working tree: a private directory (0700) of the system's temporary directory holds the copy (files with their modes, `.git`, links copied as links and never followed, the store left out when it is inside the repository, no socket or device; links below), an empty store of its own, and the logs of the re-run. Inside, `codebase run <task> --cache --cache-home <empty home>` (a hidden flag of `run` that only names the home whose `cache/` is the store of the run, for this command) runs with the environment and the PATH `verify` received, so the plan, the keys and the tools are the user's, against that empty store, so nothing is restored; the task runs (and the tasks it needs) from a clean start and captures its outputs with the code that made the record. The two records are compared by what a restore would write: the exit status (a record is of a success), and the output tree: the bytes of each file, its executable bit, each link and its target, each empty directory, by path. The logs are not compared, since they hold times. The key of the task in the copy must be the one that was looked up: when a task it needs is not reproducible its key changes, and the task is said not re-run.

```
reproducible      packages/a#build  3f2a9c01d4be
NOT REPRODUCIBLE  packages/a#stamp  91c0aa7e5d12: error[CBK-0611]: file out/now.txt changed (5b1c… → e07a…)
verified 2 of 14 tasks with a record: 1 reproducible, 1 not reproducible, 0 not re-run
```

Exit 1 when a task is not reproducible (CBK-0611: the exit status or the first path that differs), 0 otherwise; a task that could not be re-run (CBK-0612: the copy could not be made, the run did not start, a task it needs failed) is a warning and does not change the exit. `--fix` removes the records proven wrong, one by one and under the store lock taken shared, and only a record that is still the one that was compared (a record another run stored meanwhile is kept and said). Nothing else of the store changes: `verify` writes nothing to it, takes no use of a record, and holds the lock only while it reads the records and while it removes, never while a task re-runs, so a collection is not kept waiting. The working tree, `.git` and the files a link points to are only read.

**Links in the copy.** A link whose target is absolute and inside the working tree (`packages/a/side -> /home/me/repo/shared`, or the same written through another spelling of the root) is made, in the copy, to point at the same path inside the copy, so a re-run that writes through it writes into the copy. A relative link is copied as it is. Then every link of the copy is resolved as the system would (links followed one after the other, a `..` going up from where a link led): when one lands outside the copy (an absolute target outside the working tree, `/usr/lib/x` or `/home/me/other`, or a relative one that climbs out, `../../../shared`), no task is re-run in that copy: the task is said not verifiable, `not re-run` with CBK-0612 and the link named, and nothing is followed. So `verify` never writes into the working tree or elsewhere through a link; a task that writes to an absolute path by itself is not stopped (there is no sandbox), which `codebase run --observe` shows.

The copy is removed when a verification ends, and on Ctrl-C, SIGTERM and SIGHUP (the re-run is told to stop, the copy is removed after it ended, exit 130). A copy left by a `kill -9` is a directory `codebase-verify-<pid>-<n>-<time>` of the temporary directory: it can be removed by hand. A task that writes outside its `outputs`, or reads what its `inputs` do not name, is seen by `codebase run --observe` (`docs/observe.md`) and not by `verify`, which compares outputs only. The copy costs the size of the working tree for each task re-run, node_modules included, so the default sample is small.

### The stat cache and the listing

Two things a run does not do again (MIS-0067), both only skipping work: a key is the key of the code before, bit for bit.

**The stat cache** keeps the SHA-256 of the files the keys read, in `$CODEBASE_HOME/meta/stat/<SHA-256 of the root path>`, one file for each worktree (the name is the one `cache stats` gives a worktree), about 100 bytes for each file, replaced and not appended; `cache gc` and `cache stats` do not look at it. For a regular file it holds the path, the size, the modification time and the change time in nanoseconds, the inode, the device, the time the file was hashed, and the digest. A run reads it once when it starts and writes it when it ends, only when something changed in it and only when the task cache is on: `--no-cache`, `--observe`, the machine and the repository switches turn it off with the rest. The file is versioned, written under a temporary name and renamed, so two runs at once never read a torn file; an empty, cut, corrupt or unknown-version file is ignored and replaced, never an error, and a file the run cannot write is not a problem of the run. `codebase explain hash` and `cache verify` do not use it, and print what they printed.

A digest is **trusted** only when the stat of the file is the one recorded on every field (size, modification time, change time, inode, device) and the file was stable for at least 2 s before it was hashed (`max(mtime, ctime) + 2 s <= the time it was hashed`), the "racy clean" rule of git's index: a file written twice within one tick of the clock has two contents and one stat, so a file modified within 2 s of being hashed is hashed again, every time, until it is older. A time in the future (a network file system whose clock is ahead) is never trusted. Any other difference is a read, and the entry is replaced. The change time cannot be set by a program, so a rewrite that puts the old size and the old modification time back (`utimes`) is read. The executable bit and the links are read from the disk each time; only the digest of a regular file is kept; an entry whose path is no longer listed is dropped when the file is saved. Where a system gives no change time (Windows) nothing is kept and every file is read, as before.

**The listing** of the files of the repository (`git ls-files`) is made again after every task that ended, since a task may have written files other tasks read, except after a **hit** that left it as git would list it now: every path the restore wrote is in the listing, or was there before the restore and was not listed (so git ignores it), nothing listed was deleted and not written again, no path written or deleted is a `.gitignore`, `.gitattributes`, `.ignore` or `.git*` file, and no other restore is under way. Then the listing is kept; the files already read in the run are forgotten, since a restore changed them, so the next key reads their stat again (and the stat cache gives the digest of those the restore did not touch). A task that ran (a miss, a task that is never cached, a built-in step, a failure) drops the listing, as before. The projects, the files each owns and the lockfiles that a key shares are made once for a listing, not for each key.

### The cost of hashing

The key of a task reads its input files and hashes them. MIS-0056 measured what that costs on a **warm** run, where every task is a hit, with `CODEBASE_CACHE_TIMING=1`, which makes a run with the cache on print on standard error, at its end, the time spent on keys, on reads of the store and on restores (a development aid: its output is not a contract). Release build, a task `noop` (`run = "true"`, `inputs = ["**"]` or `["src/**"]`, no outputs) in every project, `--jobs 8`, one machine, a cold run, then three warm runs (the files being older than 2 s), the median of the three:

| Repository | Files | Tasks | `plan` | warm run | keys | store reads | restores |
| --- | --- | --- | --- | --- | --- | --- | --- |
| this repository | 2,602 | 330 | 57 ms | 0.47 s | 48 ms (10 %) | 12 ms | 3 ms |
| generated | 10,002 | 2,000 | 154 ms | 4.0 s | 146 ms (3.6 %) | 114 ms | 27 ms |

The same method, on the code before MIS-0067 (the files are those of today; the first line of the table of MIS-0056 had 2,443 files, 318 tasks, a warm run of 5.1 s and keys of 4.6 s):

| Repository | Files | Tasks | `plan` | warm run | keys | store reads | restores |
| --- | --- | --- | --- | --- | --- | --- | --- |
| this repository, before | 2,602 | 330 | 73 ms | 6.4 s | 5.65 s (88 %) | 18 ms | 5 ms |
| generated, before | 10,002 | 2,000 | 160 ms | 99.7 s | 92.7 s (93 %) | 157 ms | 37 ms |

So the hashing of a warm no-op is inside the budget of DEC-0021 and DEC-0060 (10 % of the run), and well under it on a repository of 2,000 tasks. The warm run that is left is the run's own: the plan, the scheduler, one line for each task, a lookup and a restore for each hit. What brought it down was three things: the digest of a file read from the stat cache, the listing kept across hits, and the shared layout (the projects, the files each owns, the lockfiles) made once for a listing: after the first two, the keys were still 37 % of the warm run on this repository, because each key walked every listed file to build that layout again.

A cold run (no stat cache, a store with nothing) costs what it did: this repository 8.3 s before and 8.2 s after, the generated one 112 s before (five runs, 107 to 116 s) and 117 s after (six runs, 113 to 121 s, a mean 4 % over, inside the spread of the old runs); it starts 2,000 processes and lists the files again after each, which is most of it. The generated repository is made by a script of `work/missions/MIS-0067-persistent-stat-cache/report.md`.

The cache can be shared between machines through a REAPI server such as bazel-remote: the client exists and is tested (`docs/remote-cache.md`), `codebase run` does not use it yet.

## The encoding

`codebase-cache`, module `key`, writes the preimage and takes its SHA-256; nothing in it reads a file or the environment.

- A field is its length as a `u64` little endian, then its bytes. A string is its UTF-8 bytes, a digest its 32 bytes, a flag one byte, `key_schema` four bytes (`u32` little endian).
- A list is its count as a `u64` little endian, then its items. Every list is sorted by the bytes of its fields, except the words of a command, the processes of a `&&` chain and `env_files`, whose order is the order they are used in.
- An optional value is a presence byte, `0` or `1`, then the value when present. An unset `hashed` variable is `0`.
- A command is a tag byte, `0` for a `run` (its processes, each its `NAME=value` pairs then its words) and `1` for a `script` (the shell id, then the text).
- The preimage is the domain tag `codebase-task-key`, `key_schema`, then the components above in their order; the component `engine`, when the task has one, is the last (the capability, the engine and the mode as strings, then the two digests, then the digest of the rendered config when there is one), and nothing is written for a task without it. The digest of a component printed by `explain hash` is the SHA-256 of its bytes in the preimage.
- The digest of the list of files of a project is `codebase-file-list`, `key_schema`, then the entries sorted by path, each a tag byte (`0` a file, `1` a link) and its fields.

Two different sets of components never give the same bytes (a property test), and a corpus of encoder outputs, written by an encoder in another language (`tests/fixtures/cache/key-schema-1/`), fails when the encoding changes without a new `key_schema`. The record of a key for a store that speaks REAPI is in `codebase-cache`, module `record` (DEC-0054).

## A task with no key

A task with no key runs every time, with the reason printed. Schema 1 never guesses an input.

- A task with no `inputs` that select a file.
- An input entry the matcher cannot read: `^:outputs`, `@file:` sets, braces, brackets, a backslash, a `..` after a glob, an exclusion that is none of these.
- A selected symbolic link whose target leaves the repository, and a selected file that cannot be read (a directory where a file is listed, a permission).
- A selected path that is a submodule (an input glob reaches the path of a gitlink, or may name files under one: the literal start of the entry, such as `src/sm/` in `src/sm/**`, is a gitlink or goes through it, or the entry has a wildcard and a gitlink is below the directory its literal start is in, as `src/sm` is for `src/**/*.ts`, `src/*/*.txt` or `**/*.ts`; a gitlink outside that directory changes nothing; a `!` entry skips a gitlink only when it excludes everything under it for sure: it matches the gitlink path itself (as `!src/sm`, `!src/s*`, `!**/sm`, `!src/**`), or it is such a glob followed by `/**` or `/**/*` (`!src/sm/**`); an exclusion of some names under it (`!src/sm/*.js`, `!**/x`) skips nothing; the rule is conservative, it does not look for what the submodule holds), and a project the task depends on that holds one. Keying a submodule by its commit would be a new component, so a new `key_schema`.
- A selected file, a selected link target or a file of a dependency project whose name is not valid UTF-8: the key encodes text, and a name that is not text would give two different files one key. A name that is not valid UTF-8 and that no task selects, even beside a manifest or a selected file, changes no key.
- A task that needs a task with no key.
- A `run` that cannot be split into words, and an environment file that cannot be read.

## Codes

The codes of the keys, from `CBK-0600`, then those of the store, from `CBK-0605`, then those of its upkeep, from `CBK-0610`, and the contract's `[cache]`, `CBK-0613`:

- CBK-0600: no key, the task has no `inputs` that select a file, or an entry of `inputs` is one the matcher cannot read (`^:outputs`, `@file:`, braces, brackets, a `..` after a glob). Write the entries as paths and globs, or leave the task without a key.
- CBK-0601: no key, a selected file cannot be read (a directory where a file is listed, a name or a link target that is not valid UTF-8), a selected symbolic link points outside the repository, or a submodule is selected, named by the start of an input, or in a project the task depends on.
- CBK-0602: warning, an entry of `inputs` matched no file. The task has its key; the entry is probably misspelled or the files do not exist yet.
- CBK-0603: no key, a task it needs has none; the message names it.
- CBK-0604: no key, the `run` of the task cannot be split into words, or an environment file of `[env]` or of the task does not exist or cannot be read.
- CBK-0605: warning, the store cannot be used: a directory or a file of it cannot be made, written or locked, or a link stands where it expects a directory. The run goes on without the cache. Fix: make `$CODEBASE_HOME/cache` writable by you, or remove it.
- CBK-0606: warning, a record or a blob is missing or does not match its digest: it was removed and the task runs. Nothing to fix; if it repeats, the disk is failing.
- CBK-0607: warning, a record was refused because it names a path or a link that the outputs of the task do not cover or that could leave the project, or because the working tree is in the way (a file or a link where a directory is needed): the task runs. A record that names what it must not is removed. Fix: nothing for a removed record; for a tree in the way, remove the file or link it names.
- CBK-0608: warning, the outputs of a task could not be captured (an output that cannot be read, a link that leaves the project, a name that is not stored, a write of the store that failed): nothing is stored for the task and its result is as without the cache.
- CBK-0609: warning, the outputs of a task are over the bounds of a record (100 000 entries, 4 GiB, or a log over 64 MiB): nothing is stored for the task.
- CBK-0610: error, `cache gc` or `cache verify` waited ten minutes for the lock of the store, which runs hold shared, and did not get it. Fix: wait for the runs to end, then run it again.
- CBK-0611: error, `cache verify` re-ran a task and its outputs or its exit status are not what its record says: the task is not reproducible (it reads the clock, a random number, a file outside its inputs). The message names the first path that differs. Fix: declare what it reads, or make the task deterministic; `--fix` removes the record.
- CBK-0612: warning, `cache verify` could not re-run a task (it could not copy the working tree, or the run did not start), or did not, because a link of the working tree points outside it and the re-run could write there: nothing is said of its record. Fix for a link: make it relative and inside the repository, or leave the task unverified.
- CBK-0613: error, `[cache] enabled = true` in `codebase.toml` or a layer: a repository cannot turn the task cache on (DEC-0066). Fix: remove the key, or write `enabled = false` to turn the cache off for the repository.

## Limits

- The cache is on unless turned off (above), and the store is collected by `cache gc` and, when it is over its limit, at the end of a run that stored something (above).
- The files of the repository are listed again before each key computed after a task that ran ended (a hit that left the listing as git gives it now keeps it), and a file hashed within 2 s of its last change is hashed again by each run until it is older (above, "The stat cache and the listing"): a repository whose tasks run often, or whose files are written all the time, pays for it. The stat cache holds nothing on a system that gives no change time (Windows).
- `cache verify` compares outputs and the exit status only: a task that reads something its `inputs` do not name and writes the same outputs is reproducible for it. It copies the working tree for each task it re-runs, and runs the plan, the keys and the tools of the machine it is on: it checks a task, not a machine.
- The least recently used record goes first, by the modification time of its file: a copy of the store made without the times, or a file system that does not keep them, orders the records as it finds them.
- The automatic collection looks at the size of the store, a walk of its names, only after a run that stored something; a store that grows by other means, or that is over a `max_size` lowered since and only read by runs that hit, is collected by `cache gc`.
- `cache verify` does not re-run a task in a working tree that holds a link pointing outside it (CBK-0612), whatever task it is: the copy is the whole working tree, and any task could reach the link.
- The allowlist of the strict environment (`TERM`, `HOME` and the like) is not in the key (DEC-0062): a task whose result depends on one needs it in `hashed`.
- A tool a script finds outside the PATH Codebase builds, as the `rust` layer's scripts search for `cargo`, is known to the key only through `rust-toolchain.toml` and the identity of the native files.
- The reports (`reports`) of a task are not among its outputs: a hit does not restore them, and a flaky or a failing task is never stored.
- A restore checks each directory with `symlink_metadata` before it writes in it and creates each file with `create_new`, so it never writes through a link it can see. Between a check and a write, another process of the same user that swaps a directory for a link can still redirect the write: `std` has no `openat`. The store is for one user (`docs/resources.md`).
- A name with `:` or `\` is not stored, and a link is not restored on Windows.
- The tree of the outputs is listed again for each task that is ready after another ended, and for each task once more after its run: a repository with very many output files pays for it.
- Only successes are stored; a failure runs every time. A cached task that fails, times out or is interrupted has run from a clean start, so its previous outputs are gone and what it left is what it wrote before it stopped; nothing is stored and nothing is restored. Run it again, or with `--no-cache`, to get the outputs back.
- The store, its lock and its temporary names are the owner's (0700 and 0600 on Unix, whatever the umask); a directory a restore makes is 0755 as the umask leaves it.
- A failure to write a file in the tree (a full disk, a read-only directory) is CBK-0605: the task runs, and the record and its blobs are kept, since nothing is wrong with them.
- An undeclared write (a file outside the `outputs`) is not stored and not restored: a hit does not make it. `codebase run --observe` shows what a task writes outside its outputs (`docs/observe.md`).
- The interleaving of standard output and standard error is not kept: the record holds each log whole, so a replay prints all of one stream and then all of the other. Each stream is byte for byte.
- A store inside the repository (`CODEBASE_HOME` under the root) is not refused: it shows as untracked files, and an output pattern like `**` that covers it is uncacheable.
- A restore whose last step fails (above) cannot give back what it deleted; the task then runs and the cache stores what it wrote.
- The keys of the tasks that need generated files are those of the files present now (above).
- The mtime of a file, its permissions beyond the executable bit, and its owner are not read.
- A link is keyed by its target; the file it points to is part of the key only when an input selects it by its own path.
- The identity of a tool needs the tool installed in the store (`codebase setup`); without it the command exits 4, as `codebase exec --print-identity` does.
- A `hashed` value is hashed as the bytes the system gives, so two values that differ in bytes that are not valid UTF-8 have two keys.
- The key reads the bytes on the disk: a clone with `core.autocrlf=true` or `eol` attributes has other bytes and so other keys than a checkout with LF. The base layer rule `* text=auto eol=lf` keeps the bytes the same on every system.
- The platform in a key is the id as written: `linux-x64` and `linux-x64-gnu` are two ids and give two keys for the same machine. `codebase run` uses the full id.
