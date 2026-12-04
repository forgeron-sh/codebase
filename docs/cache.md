# The task key and `codebase explain hash`

The key of a task is a SHA-256 over everything that decides what the task produces (DEC-0060, `design/06` section 4). Two runs with the same key may share their result; a run whose key differs must not. This document is the key as `key_schema = 1` fixes it, and the command that prints it. Nothing is stored or restored yet: `codebase run` does not read keys, every task still runs every time (`docs/run.md`), and `codebase plan` prints what it printed. The command is experimental until the cache ships opt-in (DEC-0064): the keys it prints are the keys the cache will use, and a change of them is a new `key_schema`.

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

The codes of the keys, from `CBK-0600`:

- CBK-0600: no key, the task has no `inputs` that select a file, or an entry of `inputs` is one the matcher cannot read (`^:outputs`, `@file:`, braces, brackets, a `..` after a glob). Write the entries as paths and globs, or leave the task without a key.
- CBK-0601: no key, a selected file cannot be read (a directory where a file is listed, a name or a link target that is not valid UTF-8), a selected symbolic link points outside the repository, or a submodule is selected, named by the start of an input, or in a project the task depends on.
- CBK-0602: warning, an entry of `inputs` matched no file. The task has its key; the entry is probably misspelled or the files do not exist yet.
- CBK-0603: no key, a task it needs has none; the message names it.
- CBK-0604: no key, the `run` of the task cannot be split into words, or an environment file of `[env]` or of the task does not exist or cannot be read.

## Limits

- The key is printed, not used: no result is stored, restored or shared, and `codebase run` is unchanged.
- The keys of the tasks that need generated files are those of the files present now (above).
- The mtime of a file, its permissions beyond the executable bit, and its owner are not read.
- A link is keyed by its target; the file it points to is part of the key only when an input selects it by its own path.
- The identity of a tool needs the tool installed in the store (`codebase setup`); without it the command exits 4, as `codebase exec --print-identity` does.
- A `hashed` value is hashed as the bytes the system gives, so two values that differ in bytes that are not valid UTF-8 have two keys.
- The key reads the bytes on the disk: a clone with `core.autocrlf=true` or `eol` attributes has other bytes and so other keys than a checkout with LF. The base layer rule `* text=auto eol=lf` keeps the bytes the same on every system.
- The platform in a key is the id as written: `linux-x64` and `linux-x64-gnu` are two ids and give two keys for the same machine. `codebase run` uses the full id.
