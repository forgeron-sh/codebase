+++
id = "MIS-0059"
title = "Release and install leftovers: `publish` runs only an allowlist, the checksum line of `sha256sum -b`, the generated checkout pinned by commit, a clear message for a bad tag"
initiative = "INI-0011"
status = "done"
depends_on = ["MIS-0045"]
decided = ["DEC-0030", "DEC-0046", "DEC-0052"]
touches = [".github/workflows/release.yml", "codebase.lock", "layers/base/", "crates/codebase/tests/", "docs/release.md", "docs/update.md", "xtask/tests/", "examples/", "tests/", "work/notebook/", "work/runs/MIS-0059/"]
risk = "T2"
needs_owner = []
+++

## Objective

Close the open notebook notes of MIS-0045 that touch the safety of the release and of the generated install step (NB-0111 N1, N4, N6, N7; NB-0110 N4).

## Why

The `publish` job of `release.yml` holds `contents: write`; its line checks are a denylist that a reviewer bypassed with ordinary commands (NB-0111 N1). The install step of the generated `check.yml` reads only the first line of the checksum file and its pattern cannot match `sha256sum -b` output (N4). The generated `check.yml` pins `actions/checkout` by tag, not by commit (N7). A bad tag gets a misleading message (N6). `codebase update` to a base with the install step turns a `git:` repository's CI red without a word (NB-0110 N4). T2: release and a step that downloads and runs a binary.

## Constraints

- `xtask/tests/release_workflow.rs` holds `publish` to an allowlist: its steps are only `actions/download-artifact` pinned by commit and `run:` scripts whose every command is one of a fixed list (`set`, `test`, `[`, `ls`, `wc`, `sha256sum`, `grep`, `cut`, `printf`, `echo`, `gh release create`), with `shell:` absent or `bash`. The committed file passes; each bypass of `work/runs/MIS-0045/review-2.md` fails.
- The install step accepts the two spellings of `sha256sum` (`<hex>  <name>` and `<hex> *<name>`), refuses a file with more than one non-empty line, and still refuses any other name. A tag outside the allowed set gets a message that names the tag and the rule.
- The generated `check.yml` pins every action by a 40-hex commit with the tag as a comment, in the layer `base` (a new minor version, with its CHANGELOG), `examples/` regenerated with `cargo xtask shop`, the root `codebase.lock` rewritten by `codebase lock`.
- `codebase update` that brings in the install step with the default answer on a repository whose layers are not read from `gh:forgeron-sh/codebase…@<tag>` prints one line saying the CI step will fail until `codebase_install` is answered or the policy is a release tag; if that needs `crates/codebase/src/update.rs` (not in `touches`), it is a documented line in the CHANGELOG and `docs/update.md` only, and the report says so.
- Rules of `AGENTS.md`; tests first; checks guarding a fix run on the code before it.

## Out of scope

Provenance (signature, attestation: NB-0110 N1), the workspace version tied to the tag (NB-0110 N2), macOS and Windows binaries, `musl-tools` pinning (NB-0110 N6).

## Context

NB-0110, NB-0111; `work/runs/MIS-0045/`; `docs/release.md`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `publish` allowlist | `cargo nextest run -p xtask --test release_workflow`: every bypass of review 2 refused, committed file accepted, each new case failing on the old checker |
| J2 | install step | `crates/codebase/tests/ci_install.rs`: `-b` spelling accepted, two lines refused, other name refused, bad tag message; new cases failing on the old step |
| J3 | pinned checkout | the goldens of `check_workflow` show commit pins; `cargo xtask shop --check` clean; `codebase check` at the root exits 0 |
| J4 | documented | CHANGELOG of `base`, `docs/release.md`, `docs/update.md`; NB-0111 N1 N4 N6 N7 and NB-0110 N4 set to fixed or their limit stated; full gate clean |

## Stop when

- An action's commit cannot be confirmed against its tag with `git ls-remote`: record it and ask.

## Log

- 2026-12-05, orchestrator: contract written under the owner's delegation (owner in chat, 2026-12-05: "continue en autonomie et termine"), from NB-0110 and NB-0111. `ready`, runs after MIS-0058 (one branch at a time).
- 2026-12-05, coder: J1 to J4 done on `claude/project-thread-kbvpjn` (PR 66), report in `work/runs/MIS-0059/report.md`. `review`.
- 2026-12-05, reviewer (Sonnet): `valid`, no blocking finding, `ci` run 47521481535 green (1985 tests); notebook NB-0113. `docs/ci.md` reverted (outside `touches`). `done`, merged with PR 66.

