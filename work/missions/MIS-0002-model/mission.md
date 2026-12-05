+++
id = "MIS-0002"
title = "The workspace model: git files, npm and Cargo readers, kinds, edges"
initiative = "INI-0001"
status = "done"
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
- Milestones, all run locally on Linux: J1 `cargo nextest run -p codebase-ecosystems --test model` (and the extra `--test readers`) pass. J2 `cargo nextest run -p codebase-ecosystems --test differential --run-ignored only` passes: zero disagreement with `cargo metadata --no-deps` on this repository and on the Cargo fixture (renames, `workspace = true`, target tables, `exclude`), with the independent manifest graph on the npm fixture, and with the links `npm install --package-lock-only --offline` (npm 10.9.9) writes for a local-only workspace. J3 `cargo nextest run -p codebase --test workspace_cli` passes. The CI commands (`cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, `cargo deny check` with cargo-deny 0.21.0, `cargo xtask lint-selftest`) pass. The differential tests are marked `#[ignore]` and a new CI step runs them (`--run-ignored only`).
- UNVERIFIED: everything on macOS and Windows (CI has not run on this branch). The tests that build git repositories set `user.name`, `user.email`, `commit.gpgsign`, `init.defaultBranch` and `core.autocrlf` explicitly and use `GIT_CONFIG_NOSYSTEM`; the shallow clone uses `--no-local --depth 1`; no symlink and no case-sensitive-only name is used. `bun pm ls` was not used as an oracle: it needs a lockfile and bun is not on the CI images; `npm` is, and the npm lockfile check is skipped (with a message) when `npm` cannot be started. `npm.cmd` is used on Windows; that is untested.
- New dependencies, none new to the lockfile: `codebase-model` uses `serde` 1.0.229, `serde_json` 1.0.154, `schemars` 1.2.3 and `toml` 1.2.2 (already pinned for the contract); `codebase-ecosystems` uses `toml` 1.2.2 and `serde_json` (tests); `codebase` uses `jsonschema` 0.63.1 and `serde_json` (tests). `deny.toml` needed no change. The `git` subprocess is the git access (DEC-0046), `gix` stays banned outside `codebase-vcs`.
- Crate boundaries: `deny.toml` lets only `codebase-model` and `codebase` depend on `codebase-contract`, so `codebase-ecosystems` reaches the contract types through `codebase_model::contract` (a re-export). `codebase-model` takes the contract text only to give diagnostics and declared edges a line; it parses it again with `toml`.
- Interpretations where the design is silent or two documents disagree, for the owner to confirm or change: (1) Scopes are `runtime`, `dev`, `build` as the mission says (design/03 lists peer and optional too): `peerDependencies` and `optionalDependencies` are `runtime`. A declared `depends_on` edge is `runtime`. (2) Projects: a package manifest is a project when it is a native workspace member or stands alone; an npm workspace root is a shell and a Cargo virtual workspace root has no package, so neither is a project unless a kind's glob matches its directory (or, for Cargo, `projects = "workspace"`). Default granularity is one project per Cargo workspace (design/02 §3.9: Forgeron's `crates`) and one per npm package; `[ecosystems.<name>] projects = "members"|"workspace"` overrides it. A workspace taken as one project lists `members` and gets an alias `cargo:<member>` per member; `depends_on = ["crates:fg-blueprint"]` resolves as `<project>:<member>`. (3) Unclassified notices are `info`, or `warning` under `[policy] classify = "all"` (the mission; design/02 §3.2 says warning and error). Notice code `CBK-0202`. (4) New codes: `CBK-0200` manifest unreadable (its location is a line of the manifest named in the message), `CBK-0201` `depends_on` names no project, `CBK-0202` unclassified, `CBK-0203` files cannot be listed. `CBK-0103` is reused for a project two kinds match. The same-ecosystem declared edge that design/02 §9 makes an error (`CBK-0211`) is not reported: it is the rule `edges-match-manifests` of a later mission, the model only records the edge with its provenance (design/10 §4 also uses CBK-0211 for an example about apps, the two documents disagree on the code). (5) npm: `workspace:` ranges are always edges; `file:` and `link:` are edges when they point at a package directory; a registry range is an edge only when the repository package's version satisfies it (a small semver subset: `^ ~ >= > < <= =`, `x`/`*`, hyphen ranges, `||`); tags, URLs, git and `catalog:` specs are not edges; `overrides` and `resolutions` are ignored. `pnpm-workspace.yaml` is not read (the mission lists `package.json` workspaces). Language is `typescript` with a `tsconfig.json` or a `typescript` dependency, else `javascript`; a kind's `language` replaces it. (6) Cargo: an edge is a dependency with a `path`, directly or through `[workspace.dependencies]`; path dependencies inside the workspace directory that are not listed in `members` are not made members automatically; `[patch]`, `package.workspace` and `default-members` are ignored.
- Git source: it models the index (staged content), not the working tree, so an unstaged edit is not seen and an untracked file is not listed. `codebase.toml` itself is read from the working tree, as `check --contract` does. `codebase workspace` exit codes: 0 printed, 1 manifest unreadable, 2 contract invalid or missing, 4 no `git` or not a repository. Without `--json` it prints a short text summary.
- Deviations from `touches`: `schema/codebase-workspace-1.json` and `.github/workflows/ci.yml` (the differential step) and `design/14-decisions-log.md` (the DEC-0046 row, kept in step with the decision files as `work/README.md` asks) are outside the list; the example `crates/codebase-model/examples/generate-schema.rs` regenerates the schema.
