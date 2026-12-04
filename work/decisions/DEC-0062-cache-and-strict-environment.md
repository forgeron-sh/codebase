+++
id = "DEC-0062"
title = "The cache and the strict environment: `hashed` values and Codebase's own variables are in the key, `pass` names are in it without their values, the allowlist is outside it"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0004", "MIS-0054", "MIS-0055", "MIS-0056", "design/06"]
+++

## Context

`codebase run` gives every task a strict environment (`docs/run.md`): the allowlist of `codebase exec --strict` (`HOME`, `USERPROFILE`, `TMPDIR`, `TEMP`, `LANG`, `TERM`, `CI`, the proxy variables, every `CODEBASE_*`, and on Windows `SystemRoot`, `WINDIR`, `PATHEXT`, `TEMP`, `TMP`), the names of `pass` and `hashed` taken from Codebase's environment, the variables of environment files, the `NAME=value` words of a `run`, and a `PATH` built by Codebase. `loose` mode is refused (CBK-0527). `design/06` §4 hashes `env_hashed` and env files, leaves pass-through values out and lists them in `--summarize`; §15 C2 relies on strict mode so that an undeclared variable never reaches a task. DEC-0058 adds `CODEBASE_MATRIX_*` variables that Codebase sets.

## Options

a. Hash every variable a task sees (the allowlist included): a new `TERM` or `TMPDIR` would miss everything, and two worktrees would never share.
b. Hash what the contract declares as meaningful: `hashed` values, file contents, `run` words, Codebase's own variables; put the names of `pass` in the key without their values; leave the allowlist out; say all of it in `explain hash` and `--summarize`.
c. Refuse to cache a task that has any `pass` name.

## Choice

Option b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it.

1. **In the key** (DEC-0060): the names and values of `hashed` (of `[env]` and of the task), an unset name distinct from an empty one; the contents of the environment files; the `NAME=value` words of a `run` (they are part of its argv as parsed); the `CODEBASE_MATRIX_*` variables Codebase sets; the toolchain identity in place of `PATH`; `GOTOOLCHAIN=local` when the contract has a `go` entry (a constant of the definition).
2. **Names only**: the names of `pass`, so that declaring or removing a pass-through changes the key, while its value does not.
3. **Outside the key**: the values of `pass`, and the whole allowlist (`HOME`, `TMPDIR`, `LANG`, `TERM`, `CI`, the proxies, the Windows names, every inherited `CODEBASE_*`). A task whose result depends on one of them must name it in `hashed` (a variable may not be both `pass` and `hashed`; it is then `hashed`).
4. **Shown**: `codebase explain hash` and `--summarize` list, per task, the passed names (with "value not hashed") and the allowlist names that were set, never a value of either. A `hashed` value is not printed either: its digest is.
5. **Never cached**: the built-in step `codebase:check`, which runs with the environment `codebase run` received, not the strict one (`docs/run.md`). `loose` stays refused, so no task runs with an environment the key does not describe.
6. **Variables of Codebase's own environment named `CODEBASE_MATRIX_*` never reach a task**: the value a task sees is the one Codebase set for its instance, or none (DEC-0058).

## Consequences

- C2 of `design/06` §15 holds with the cache on: an undeclared variable cannot reach a task, so it cannot change its result behind the key.
- A tool that reads `LANG` or `TERM` and changes its output accordingly can give a stale hit if the user changes them: the documentation of the cache names that limit and the fix (`hashed = ["LANG"]`).
- Values never appear in the store's metadata either: the key preimage blob holds the digest of each hashed value, not the value.

## Revisit

A false hit in the corpus traced to an allowlist variable; a request to cache `codebase:check`.
