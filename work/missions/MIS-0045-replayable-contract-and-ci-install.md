+++
id = "MIS-0045"
title = "A contract any machine can replay: layers from a versioned source, and a generated CI that installs `codebase`"
initiative = "INI-0011"
status = "ready"
depends_on = []
decided = ["DEC-0030", "DEC-0046"]
touches = [".github/workflows/release.yml", "crates/codebase/src/scaffold.rs", "crates/codebase/src/main.rs", "crates/codebase/tests/", "layers/base/", "docs/", "xtask/", "examples/", "tests/", "work/notebook/"]
risk = "T2"
needs_owner = []
+++

## Objective

1. `codebase new` and `codebase add` record in `codebase.toml` and `codebase.lock` the source the layers were read from. Today a `--policy path:<dir>` is recorded as an absolute path of the author's machine (`path:/Users/<name>/codebase/layers/base`), which no other machine or CI can read. With `--policy gh:<owner>/<repo>@<tag>` (already supported) the contract holds that source, and `codebase check`, `update` and `run` on a fresh clone read the layers from it. A `path:` source stays allowed for local tests but `codebase new` says in one line that the result is not replayable elsewhere.
2. The generated `.github/workflows/check.yml` installs `codebase` before `codebase check`, from a step the organisation names with one question (`codebase_install`, default: download the release asset of the pinned version and verify its SHA-256), instead of a comment asking the reader to do it.
3. A documented way to cut a release of `codebase` (a tag, the binary per Linux target, a checksum file) that both the layers' `gh:` source and the install step use. Only the Linux binary is built and published now (the owner's decision: macOS and Windows later).

## Why

On 2026-12-03 the generated contract recorded `path:/Users/elydelva/codebase/layers/base` and the CI step `codebase check --strict` could not run on a runner without `codebase`. The first migration, Ward and then the whole organisation, depends on both.

## Constraints

- T2: the install step downloads and runs a binary. It verifies a checksum, uses https only, never prints a token, and the workflow gets `permissions: contents: read`. Full review lane (`work/FLOW.md`).
- The release is a human act (a tag the owner pushes). This mission writes the workflow that builds on a tag and the documentation; it does not publish.
- No new dependency in the engine unless the existing fetch crate cannot do it.
- Never edit a decision.

## Acceptance checks

1. `codebase new demo --policy gh:forgeron-sh/codebase@<tag> ...` then, on another clone with no copy of the repository, `codebase check` passes.
2. The generated `check.yml` passes `actionlint` and, on a Linux runner, installs the pinned version and runs `codebase check --strict`.
3. A `path:` policy prints the "not replayable" line and the lock records a relative or named source, never an absolute home path.

## Out of scope

macOS and Windows binaries, a package manager (`brew`, `cargo binstall`), auto-update of the layers, the remote cache.

## Log

- 2026-12-03 created from the hand test of `demo-rust`.
- 2026-12-04, owner (decision card in chat): the `codebase` binary is distributed as a GitHub release of forgeron-sh/codebase, a Linux binary and its SHA-256, at a tag the layers are read at; the generated CI installs the pinned version from it and verifies the checksum. `needs_owner` cleared.
- 2026-12-04, orchestrator: `.github/workflows/release.yml` added to `touches` (Objective 3 asks for the workflow that builds on a tag). The tag push stays the owner's act: when a check needs a published release, the coder stops and asks for it through the orchestrator.
