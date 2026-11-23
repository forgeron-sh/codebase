+++
id = "MIS-0002"
title = "The workspace model: git files, npm and Cargo readers, kinds, edges"
initiative = "INI-0001"
status = "running"
depends_on = ["MIS-0001"]
decided = ["DEC-0007", "DEC-0004"]
touches = ["crates/codebase-model/", "crates/codebase-ecosystems/", "crates/codebase-vcs/", "crates/codebase/", "tests/fixtures/model/", "Cargo.toml", "Cargo.lock", "deny.toml"]
risk = "T1"
needs_owner = []
+++

## Objective

From a git repository and its `codebase.toml`, build the workspace model of `design/03` §1: projects (by path, with aliases), their kinds (by glob), their language, and the edges between them with provenance. Expose it as `codebase workspace --json`.

## Why

Every rule is a function of the model. Reading native manifests instead of duplicating them (DEC-0007) is what keeps the contract small.

## Constraints

- `codebase-model` and `codebase-ecosystems` are pure: they take bytes and a `FileSource` trait (list files, read at path), never the disk or git. `codebase-vcs` implements `FileSource` over the git index (tracked files, not the working tree's untracked noise) and is the only crate allowed to use the git library or subprocess.
- Readers: npm (`package.json`, workspaces, `workspace:*`), Cargo (`Cargo.toml`, workspace members, path dependencies). Python and Go readers come later (DEC-0041). Edges carry `from`, `to`, `scope` (`dev`, `build`, `runtime`), version requirement and the file and line they come from.
- A directory with a recognised manifest but no kind is "unclassified" (info, or warning under `[policy] classify = "all"`). A path matching two kinds is a contract error `CBK-0103`.
- Output is deterministic: sorted, no timestamps. `--json` carries `"schema": "codebase-workspace/1"`.
- No resolver: no network, no `cargo metadata` call at runtime. `cargo metadata` and `bun pm ls` are only oracles in the differential tests.

## Spikes

- **TC-05 git access.** Baseline: `git` subprocess (`ls-files`, `show`). Candidate: `gix`. Pass criteria: works on shallow clones, sparse checkouts and linked worktrees on Linux, macOS and Windows; listing a 5,000-file repo takes under 200 ms warm. Choose gix only if it passes and is not worse than the subprocess baseline by more than 2x; otherwise ship the subprocess. Record the result in the Log and in a new tech decision.

## Out of scope

Import-graph parsing (DEC-0012). Python and Go. Rules.

## Context

`design/03` §1, §2; `design/02` §3.2, §3.3, §3.4, §9.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | npm and Cargo workspaces become correct models | `cargo nextest run -p codebase-ecosystems --test model` over fixture repos in `tests/fixtures/model/` (npm workspace, Cargo workspace, mixed repo, unclassified dir, overlapping kinds, a cross-ecosystem edge declared in the contract) |
| J2 | the readers agree with the ecosystem tools | a differential test (`cargo nextest run -p codebase-ecosystems --test differential -- --ignored`, run in CI) compares edges with `cargo metadata` on this repository and with the lockfile-free manifest graph on an npm fixture; zero disagreement |
| J3 | the CLI exposes the model | `cargo nextest run -p codebase --test workspace_cli`: `codebase workspace --json` is byte-identical across two runs and validates against `schema/codebase-workspace-1.json` |

## Stop when

The spike fails on every candidate. A manifest feature needs a resolver to model correctly.

## Log

- 2026-11-23: spike TC-05 run first. Linux x86_64, git 2.43.0, rustc 1.93.0, synthetic repo of 5,000 files. Listing with blob ids: `git ls-files -s -z` 3.7 ms warm median, gix 0.90.0 (features `sha1`, `index`, `worktree-mutation`; builds on 1.93.0) 1.0 ms. Reading 100 blobs: 164 ms with one `git show` per file, 6.2 ms with one `git cat-file --batch`, 1.4 ms with gix. Shallow clone, cone sparse checkout (files skipped on disk are read by blob id) and linked worktree all work with both and list the same 5,000 entries. gix costs 171 crates. NOT verified: macOS and Windows for either candidate (no machine here), and the 200 ms budget there. Outcome: ship the `git` subprocess baseline, recorded in DEC-0046 (`kind = "tech"`, accepted). No dependency added; `deny.toml` keeps the ban on `gix`.
