+++
id = "DEC-0001"
title = "The product is called Codebase; the CLI is `codebase`"
kind = "process"
status = "accepted"
supersedes = []
affects = ["DEC-0005"]
+++

## Choice and reasons

The product is **Codebase**, the binary is `codebase`, the contract file is `codebase.toml`, the lock file is `codebase.lock`, the state directory is `.codebase/`, the environment variables start with `CODEBASE_`, and the crates are `codebase-*`. It replaced the working name Hallmark on 2026-11-23, on the owner's decision. The repository is `forgeron-sh/codebase`.

## Consequences

"Codebase" is a generic word. Search visibility, npm/crates.io/PyPI availability, domains and trademark are unchecked and must be checked before the first public release; `design/13` §N records the method used for the old name. Until then the name lives in few places (the binary name, the file names, the crate prefix), so a later rename stays mechanical. Error codes use the prefix `CBK-` (the design drafts still show the old `HMK-` prefix).

## Source

Decided by the owner on 2026-11-23.
