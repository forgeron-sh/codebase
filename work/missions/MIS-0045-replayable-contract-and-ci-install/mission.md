+++
id = "MIS-0045"
title = "A contract any machine can replay: layers from a versioned source, and a generated CI that installs `codebase`"
initiative = "INI-0011"
status = "done"
depends_on = []
decided = ["DEC-0030", "DEC-0046"]
touches = [".github/workflows/release.yml", "codebase.lock", "crates/codebase/src/scaffold.rs", "crates/codebase/src/main.rs", "crates/codebase/tests/", "layers/base/", "docs/", "xtask/", "examples/", "tests/", "work/notebook/"]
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
- 2026-12-04, coder: J1 done (2222267: a `path:` source is recorded relative to the repository, `new` prints the "not replayable" line, `update` keeps it relative; a `gh:` source replays on a fresh clone). J2 in progress (7984155: base 1.3.0, the install step and the question `codebase_install`; its own checks pass). **Blocked**: changing `layers/base/` changes the tree hash the repository's own `codebase.lock` pins for `path:layers/base` (and its version, 1.2.0 to 1.3.0), so `codebase check` at the root fails (CBK-0411, test `dogfood::check_at_the_repository_root_exits_zero`, CI step "Codebase checks itself") until `codebase lock` rewrites that file. `codebase.lock` (root) is not in `touches`. Needed from the owner: add `codebase.lock` to `touches` (only `codebase lock` writes it: the `base` entry's `version` and `tree`). Nothing else outside `touches` is needed so far.
- 2026-12-04, owner (decision card in chat): `codebase.lock` (repository root) added to `touches`, as for MIS-0048 and MIS-0053 (a change of `layers/base/` moves the tree the root lock pins; only the `base` entry, written by `codebase lock`). Status back to `running`.
- 2026-12-04, coder: J2 finished (aac614f the root lock by `codebase lock`, base entry only; 90cc8c9 the tests that follow the tree name base 1.3.0, the update from a release tag, the golden of a `gh:` policy, the `shop-v2` fixture moved to 1.4.0; 6257799 `cargo xtask shop`). J3 done (d92158f tests, 692b482 `release.yml` and `docs/release.md`). One J1 test fixed after its commit (the `path:` policy beside the repository; NB-0110 N3). actionlint 1.7.7 clean on `release.yml` and the generated `check.yml`. CI `ci` 47449445594 green on 952c316. Report `work/runs/MIS-0045/report.md`, leftovers NB-0110. Acceptance 1 on the real GitHub and the runner half of acceptance 2 need the owner's first release tag: post-merge steps in the report. Status `review`.
- 2026-12-05, orchestrator: review round 2 `valid` (951dd84); B1 of round 1 fixed. Gate: fmt and workspace clippy clean locally, `ci` run 47453358377 green on 60b5d05 (1958 tests). Non-blocking findings in NB-0111. Status stays `review` until the post-merge steps of the report pass: the owner pushes the first `v<X.Y.Z>` tag, `release` is green with the asset and its `.sha256`, and a scratch repository from `gh:forgeron-sh/codebase@v<X.Y.Z>` installs that tag and passes `codebase check --strict`; then `done`.
- 2026-12-05, orchestrator: post-merge steps. The owner pushed `v0.1.0` on c2b3e08; `release` run 47515337935 green; the release holds `codebase-x86_64-unknown-linux-musl` and its `.sha256`, and `sha256sum --check --strict` passes on the downloaded files (static-pie binary, prints `codebase 0.0.0`, NB-0110 N2). Acceptance 1: `codebase new demo --policy gh:forgeron-sh/codebase@v0.1.0 --layer base --defaults` with the released binary, then `codebase check` on a fresh clone with no copy of this repository: exit 0, `extends` and the lock both `gh:forgeron-sh/codebase//layers/base@v0.1.0`. Acceptance 2: the generated step `Install codebase` (pinned `v0.1.0`) run under bash with `RUNNER_TEMP` and `GITHUB_PATH` installs the released binary, and `codebase check --strict` with it exits 0; not run on a GitHub runner of a scratch repository (the agents' access is limited to this repository). Status `done`.
