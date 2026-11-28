+++
id = "MIS-0024"
title = "Write safety: atomic writes of the lock and the contract, and a lock that is never erased"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0023"]
decided = ["DEC-0039"]
touches = ["crates/codebase/", "crates/codebase-template/", "crates/codebase-store/", "tests/fixtures/", "tests/expect/", "docs/cli.md", "docs/store.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase.lock` and `codebase.toml` are never left half written, and `codebase lock` can no longer destroy the tools of a lock it could not read. Two notebook items close: NB-0019 (data loss) and NB-0030 (plain `fs::write`).

## Why

The runner that follows (MIS-0025 and after) reads these two files before every run. A crash in the middle of a write, or a lock silently rewritten without its `[[tool]]` entries, would make every later check lie. Both defects were found by reviews (MIS-0019, MIS-0022) and left open on purpose until a mission touched `extends.rs`.

## Constraints

- One function, `write_atomic(path, bytes)`, in `codebase-template` (the crate that already owns the format-preserving writes) or in `codebase-store` if the template crate cannot hold it without a new dependency: it writes `<name>.tmp-<pid>-<n>` in the same directory, syncs the file, renames it onto `path`, and removes the temporary file when anything fails. The rename of a file onto an existing one is atomic on Unix; on Windows `std::fs::rename` replaces an existing file, which is the behaviour used (state in `docs/store.md` what was measured, and what was not). The bytes written are exactly the bytes given: no change of line endings, no trailing newline added.
- Every write of `codebase.lock` and `codebase.toml` of the binary uses it: `crates/codebase/src/extends.rs` (`lock`), `setup.rs`, `tool_add.rs`, and any other writer of the two files the coder finds by grep (`scaffold.rs` writes the files of a new project and is not in scope unless it writes these two). `tool add` writes both files: it prepares both temporary files first, then renames the lock, then the contract; a failure before the first rename leaves both untouched, and a failure between the two renames is the one state `codebase check` already reports (CBK-0453/0454) and a second `tool add` repairs; say so in `docs/cli.md`.
- `codebase lock`: when `codebase.lock` exists and cannot be read as a lock, the command refuses with exit 2 (the contract/lock invalid code of the other commands), a message naming the file, the reason and the way out (`fix or remove the file by hand`), and writes nothing. When the file does not exist, it is created as before. When it exists and parses, its `[[tool]]` entries are kept as before. A lock that parses but whose tool entries fail the checks of MIS-0019 is not refused here (that is `codebase check`'s job).
- A stale temporary file of a crashed write (`*.tmp-*` next to the two files) is not cleaned by this mission and is not read by anything; `docs/cli.md` says that it can be deleted.
- No new third-party dependency. Rust rules of `AGENTS.md`. Error codes, if a new one is needed, from the first free `CBK-` number (grep the crates and `docs/*.md`; the highest used so far is CBK-0516), described once.
- CI portability lessons of the previous missions apply: no shared test helper that is unused on one platform (`dead_code` under `-D warnings`), short temp paths, no `#!/bin/sh` fixtures, tests that need a read-only file must clear the attribute before cleanup.

## Spikes

None.

## Out of scope

`codebase.toml` writes by `update` and the migrations (they have their own transaction, MIS-0012 to MIS-0016). Locking against two processes writing at once. Fsync of the directory after the rename. Any change to the lock format.

## Context

NB-0019, NB-0030, NB-0031; `crates/codebase/src/extends.rs`, `setup.rs`, `tool_add.rs`; MIS-0019 and MIS-0022 (Log and reviews); `docs/cli.md`, `docs/store.md`; DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | a write is whole or absent | `cargo nextest run -p codebase-template --test atomic_write` (or the store's): the bytes written equal the bytes given on the three systems; a failure injected before the rename (an unwritable directory, a path that is a directory) leaves the target byte for byte as it was and no temporary file; a target that already exists is replaced; two writes in a row leave no temporary name; a name with several dots works |
| J2 | `codebase lock` keeps what it cannot read | `cargo nextest run -p codebase --test lock_keeps_tools`: with a lock holding two tools, `codebase lock` keeps them byte for byte; with a lock that is not valid TOML, with a lock of another `version`, and with a lock with an unknown key, the exit code is 2, the message names `codebase.lock`, and the file is unchanged byte for byte (these three failed before the code); with no lock it creates one as before; the repository's own `codebase.lock` and `examples/` are unchanged by `codebase lock` followed by `cargo xtask shop --check` |
| J3 | the commands of MIS-0022 use it | `cargo nextest run -p codebase --test tool_cli --test setup`: the expected outputs of MIS-0022 are unchanged; a test that makes the contract's directory read-only after the lock was prepared (Unix only; skipped with a message elsewhere) shows `tool add` leaving both files unchanged and no temporary file; the full `cargo nextest run --workspace --locked`, clippy, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

The atomic rename of a file onto an existing one cannot be made to work on one of the three systems with `std` alone: record what was measured and ask. Fixing `codebase lock` needs the lock format to change.

## Log
