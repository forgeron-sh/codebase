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

The files are those `git` lists as tracked, or untracked and not ignored (`design/06` section 8); a tracked file that is gone from the disk is not there. A submodule is listed as one path, and schema 1 does not read its commit, so it cannot be part of a key: see "A task with no key". An input entry is read with the matcher of `--affected` (`input_pattern` of `codebase-plan`): a path relative to the project, `/` for the root, `*`, `**`, `?`, and `!` for an exclusion; an entry that names a directory selects the files under it. The same code decides what a change reaches and what a key reads.

## What the key leaves out

Printed under "not in the key" for every task: the values of `pass`; the variables of the allowlist of the strict environment (`TERM`, `HOME` and the like); `timeout`; `retries`; `resources`; `reports`; the absolute path of the repository; the user; the time (the mtime of a file never changes a key); the files a task's needs generate, which are not there when the keys are printed.

To make a variable part of the key, declare it in `hashed`, for example `hashed = ["LANG"]` in `[env]` or in the task's `env`. A name in `pass` reaches the task, and a change of its value does not change the key: that is what `pass` means (DEC-0062).

## The local cache: `codebase run --cache`

The cache is **off by default and experimental** (DEC-0064). It keeps, on this machine, the result of a task under its key, and when a later run asks for the same key it does not start the task: it puts the recorded outputs back and replays the recorded logs. Two worktrees of one repository, and two repositories with the same task, share it, because the store is the machine's (DEC-0061).

### Turning it on

- `codebase run <target>... --cache` turns it on for the run, `--no-cache` turns it off, and both together are a usage error (exit 2). A flag decides alone: the configuration file is not read for it.
- With neither flag, `[cache]` in `$CODEBASE_HOME/config.toml` decides: `enabled = true` turns it on. The file is the one `[resources]` is read from (`docs/resources.md`), with one reader. A file that has a `[cache]` table and holds a value this version does not read is CBK-0537, exit 2, as for a class. A file with no `[cache]` table that is not understood is left to the classes: a run that uses no class does not read it, as before.
- `max_size = "10GiB"` is read and checked (digits and a unit, in double quotes: `B`, `KB`, `MB`, `GB`, `TB`, `KiB`, `MiB`, `GiB`, `TiB`) and is kept for the collection of the store, which does not exist yet: until it does, the store only grows (see the limits).
- Nothing in `codebase.toml` or in a layer turns it on, so a repository cannot decide that a machine caches.
- When it is on, `codebase run` prints `codebase: the task cache is on (experimental, see docs/cache.md)` once on standard error, at the start.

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
| `persistent = true` | `uncacheable` | it does not end |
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

## The encoding

`codebase-cache`, module `key`, writes the preimage and takes its SHA-256; nothing in it reads a file or the environment.

- A field is its length as a `u64` little endian, then its bytes. A string is its UTF-8 bytes, a digest its 32 bytes, a flag one byte, `key_schema` four bytes (`u32` little endian).
- A list is its count as a `u64` little endian, then its items. Every list is sorted by the bytes of its fields, except the words of a command, the processes of a `&&` chain and `env_files`, whose order is the order they are used in.
- An optional value is a presence byte, `0` or `1`, then the value when present. An unset `hashed` variable is `0`.
- A command is a tag byte, `0` for a `run` (its processes, each its `NAME=value` pairs then its words) and `1` for a `script` (the shell id, then the text).
- The preimage is the domain tag `codebase-task-key`, `key_schema`, then the components above in their order. The digest of a component printed by `explain hash` is the SHA-256 of its bytes in the preimage.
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

The codes of the keys, from `CBK-0600`, then those of the store, from `CBK-0605`, then those of its upkeep, from `CBK-0610`:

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
- CBK-0612: warning, `cache verify` could not re-run a task (it could not copy the working tree, or the run did not start): nothing is said of its record.

## Limits

- The cache is off unless asked for, and the store is collected by `cache gc` and at the end of a run that stored something (see the next section).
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
