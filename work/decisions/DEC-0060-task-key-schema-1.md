+++
id = "DEC-0060"
title = "The task key, schema 1: SHA-256 over a canonical encoding of `design/06` §4, with the projects a task's project depends on and its matrix values; a task the key cannot describe is not cached"
kind = "architecture"
status = "accepted"
supersedes = ["DEC-0022"]
affects = ["INI-0004", "INI-0006", "MIS-0054", "MIS-0055", "MIS-0056", "MIS-0057", "design/06"]
+++

## Context

`design/06` §4 specifies the key: a SHA-256 over a domain tag, a `key_schema`, the platform, the task, its command, its toolchain, its hashed environment, its inputs, its symbolic links, the keys of the tasks it needs, its declared outputs, some options, the lockfiles and the global inputs. DEC-0022 (SHA-256 against BLAKE3) was left `proposed` for INI-0004; DEC-0054 (accepted) binds the encoding to what the remote cache will carry. Since §4 was written, three things were built that the key must agree with:

- `--affected` (MIS-0039, DEC-0055) affects a task when a file of a project its project depends on changes (rule 3), not only through task `needs`. A key without those projects would give a false hit where `--affected` says "affected": a crate whose path dependency changed would replay its old test result.
- The toolchain identity (`codebase exec --print-identity`, `codebase-identity/1`, MIS-0023) names the tools on a task's PATH as one digest.
- Workflow instances (DEC-0058) are tasks with matrix values.

The glob matcher of the model (`codebase_model::path::glob_matches`) reads `*`, `?` and `**`; braces, brackets, `^:outputs` and `@file:` sets are not read (`docs/plan.md`).

## Options

Digest: a. SHA-256 (`sha2` 0.11.1, already pinned); b. BLAKE3.

Projects a task's project depends on: a. only through the keys of the tasks it `needs` (§4 as written); b. also the content of every project its project depends on, directly or not, as `--affected` rule 3 reads them.

Inputs the matcher cannot expand: a. expand them with a second glob engine; b. no key: the task runs every time, and says why.

Lockfiles: a. pruned per ecosystem now (§4.1); b. whole files in schema 1, pruning a later schema.

## Choice

Digest a, dependencies b, unreadable inputs b, lockfiles b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it. It settles DEC-0022 with its recommendation unchanged (SHA-256, schema versioned), which is why it supersedes it.

1. **Digest.** SHA-256 for the key and every blob digest, through `sha2` 0.11.1. Hex in lower case when printed.
2. **Encoding.** A canonical binary encoding: every field is length-prefixed (u64, little endian), every list is sorted by bytes and prefixed by its count, every optional value has a presence byte. Never JSON. Two different sets of components never give the same bytes (a property test, `design/06` C12).
3. **`key_schema = 1`** fixes the list below and its encoding, together with the record of DEC-0054. Any change of either is a new schema number, never an edit; a golden file of encoder outputs fails when they change without a new number (C13).
4. **Components of schema 1**, in this order:
   - the domain tag `codebase-task-key`, then `key_schema`;
   - `platform`: the run's platform id;
   - the task: project path and task name, and the matrix values of a task instance (axis, value), sorted;
   - `command`: the argv of a `run` after Codebase's parser, or the shell id and the text of a `script`;
   - `cwd`, relative to the root;
   - `toolchain`: the identity digest of `codebase-identity/1` for the run's platform (tools of the lock and native files);
   - `env_hashed`: the names of `hashed`, and of the `CODEBASE_MATRIX_*` variables Codebase sets, each with the SHA-256 of its value (never the value itself, so that the stored preimage holds no value); a name that is not set is encoded as unset, distinct from empty (DEC-0062);
   - the `NAME=value` words of a `run` are part of `command`; the contents of environment files are in `env_files`;
   - `env_pass_names`: the names of `pass`, without their values (DEC-0062);
   - `env_files`: path and blob digest of each environment file;
   - `inputs`: for each file the inputs select, its path relative to the root, its executable bit and its blob digest; files are those git lists as tracked or untracked-not-ignored (`design/06` §8), matched with the model's glob matcher, `!` exclusions applied;
   - `input_symlinks`: path and target string of each selected symbolic link (`design/06` §7); the target is not followed;
   - `dep_keys`: the id and key of each task it `needs`, sorted by id;
   - `dep_projects`: for each project its project depends on, directly or not, through the project edges of the model (manifests and `depends_on`, the edges `--affected` reads), the project path and the digest of the list (path, executable bit, blob digest) of every file of that project git lists;
   - `manifests`: path and digest of each manifest of its project;
   - `lockfiles`: path and digest of each whole lockfile of the ecosystems of its project (the names `--affected` reads);
   - `global`: path and digest of `codebase.lock` and of the manifests of `tools/`;
   - `outputs_decl`: the declared output globs, sorted;
   - `options`: `network` and `protected`.
5. **Not in the key**, and printed as such by `codebase explain hash`: the values of `pass` and of the allowlist of the strict environment, `timeout`, `retries`, `resources`, `reports`, the absolute path of the repository, the user, the time.
6. **No key, the task runs every time**, with the reason recorded (`explain hash`, `--summarize`): a task with no `inputs`; an input entry the matcher cannot read (`^:outputs`, `@file:`, braces, brackets, a `..` after a glob); a selected symbolic link whose target leaves the repository; a selected file that cannot be read. Schema 1 never guesses an input.
7. **When the key is computed**: when the task is ready (every task it needs has ended), so that files its needs generate are read as they are when it starts.
8. **Printed in full.** `codebase explain hash <target>...` prints each task's key, each component with its digest, the list of inputs, and what was left out and why, as text or as a `codebase-key/1` JSON document; with `--platform` the keys of another platform can be compared byte for byte across systems.

## Consequences

- A task's key changes whenever `--affected` would report it affected for a reason of content (input, manifest, lockfile, dependency project, global, definition, needs); the reverse is not required (the key is finer: a file rewritten with the same bytes changes nothing).
- `dep_projects` is coarse: any file of a dependency project changes the key, even one the task never reads. A finer rule is a later schema with its corpus check.
- The REAPI action digest of INI-0006 is a pure function of this key (DEC-0054).

## Revisit

Hashing above 10 % of a warm no-op run (the revisit of DEC-0022 and DEC-0021); a sharing of the store with a tool keyed by BLAKE3; a false hit in the corpus traced to a component missing from this list.
