+++
id = "DEC-0068"
title = "One dispatcher per hook, coexisting with other hook managers, never the network"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["INI-0013", "design/17"]
+++

## Context

pre-commit chains existing hooks unless told to overwrite and can uninstall; husky sets `core.hooksPath`; lefthook writes its own scripts. A developer machine already has one of them or none.

## Choice

1. `codebase hooks install` writes one POSIX `sh` dispatcher per hook in the directory of `git rev-parse --git-path hooks`, carrying a marker and a version. It runs `codebase hook run <name>`.
2. A hook that is not Codebase's makes install stop (default), chain it as `<name>.codebase-previous`, or replace it with a backup under `--force`. A `core.hooksPath` set by another tool is never rewritten without `--force`. `uninstall` restores.
3. A hook never downloads a tool and never runs `setup`; a missing binary or tool warns and passes locally by default (`on_missing`), and fails in CI.
4. `codebase setup` installs the dispatcher on a developer machine when `[hooks] install = "setup"`, and never when `CI` is set.

## Consequences

The dispatcher is the only file Codebase puts in `.git/`. Windows relies on the `sh` of Git for Windows, as husky and lefthook do. Revisit if a supported Git GUI ignores `sh` hooks.

Accepted 2026-12-05 with the recommended option of its open questions (`design/17`, `design/18`, `design/19`), by the owner's explicit delegation in the project chat (2026-12-05, 16:10 to 16:15 UTC). The owner may reopen it.
