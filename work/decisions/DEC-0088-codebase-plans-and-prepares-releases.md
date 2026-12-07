+++
id = "DEC-0088"
title = "Codebase plans and prepares releases from its model, through a release adapter (release-please first, a first-party one later); publishing stays a task"
status = "accepted"
kind = "product"
gain = "Releases computed from the graph of projects and their kinds, with changelogs that can name deliveries and missions; one ecosystem from contract to tag, without rewriting release-please up front."
risk = "Reverses a non-goal of `design/01`; the first-party adapter, if built, has to match years of release-please edge cases."
size = "L"
size_means = "Three stages of one to several missions each: a certification rule, a release plan with release-please as adapter, then prepare and tag; a first-party adapter is a later, separate bet."
review_if = "`codebase release plan` disagrees with release-please on a real repository after the first stage, or a team needs a release type no adapter supports."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

`design/01` §3 lists "a release tool" as a non-goal (release-please, changesets, cargo-release, `nx release` instead; a rule checks that a release config exists per publishable kind). `design/13` §E6 says Codebase should "certify and never release"; `design/16` F5 already foresees a `codebase release plan` but never the publish step. The owner asked on 2026-12-07 whether Codebase could handle releases and the GitHub side (tags, releases) to build an ecosystem, and whether release-please should be rewritten or used as an engine.

RES-0004: release-please 17.12.0 (Apache-2.0) is 21,948 lines of TypeScript and 31,521 lines of tests; the part a Node and Rust monorepo uses is about 8,800 lines. stackforge uses it with release type `node`, six packages, one `linked-versions` group and component tags; codebase and minifactory release by tag. Its CLI has `release-pr`, `github-release`, `manifest-pr` and `manifest-release` commands and a dry-run option, and its configuration is a JSON file.

This decision amends the release row of `design/01` §3; DEC-0042 (how Codebase releases itself) is unchanged.

## Decision

1. **Release is a native function of Codebase, run through adapters** (DEC-0083), in four steps:
   1. *plan*: which projects change, to which version, and why, from Conventional Commits and the graph of projects (a change to a library bumps what depends on it, per the versioning chosen: `linked` or `independent`);
   2. *notes*: the changelog, from commits and, where the repository has `work/`, from the deliveries and missions merged;
   3. *prepare*: the versions written into the native manifests and lockfiles, and a release pull request;
   4. *tag*: the tags and the forge release, through a forge adapter (GitHub first).
2. **Publishing is not part of it**: `npm publish`, `cargo publish`, image pushes and `wrangler deploy` are tasks of a `publish` workflow that the release triggers; they keep their own credentials and tools.
3. **release-please is the first release adapter.** Codebase renders its configuration from the model (packages from the projects of publishable kinds, groups from the versioning setting), runs it, and reads its outputs. A first-party adapter (`codebase`) is written only under DEC-0083: when it passes the same fixtures, ported from release-please's tests where they apply, and matches release-please's plan on our repositories.
4. **Stages**:
   1. a rule `release-config-matches-projects`: every publishable project is in the release configuration, and nothing else is;
   2. `codebase release plan` with the release-please adapter, compared on stackforge with what release-please does today;
   3. `release prepare` and `release tag`.
   Each stage is planned only when the previous one is done.
5. **Forge settings** (protected branches, required checks, labels) are out of scope here: declaring and checking them belongs to the fleet work (`design/09`), applying them needs organisation rights.

## Options set aside

- **Keep release a non-goal, certify only**: leaves the model unused where it gives the most (the graph of projects knows what a version bump must carry), and leaves `work/` out of release notes.
- **Rewrite release-please first**: about 8,800 lines and 31,500 lines of tests to match before any value; the risk sits in the edge cases (RES-0004).
- **Publish from Codebase**: irreversible actions with registry credentials, each registry with its own rules; a task does it as well.

## Consequences

The release-please configuration of stackforge becomes generated, then can disappear if the first-party adapter replaces it. Codebase and minifactory can adopt release plans without release-please. `design/01` §3 needs its release row updated when this is accepted.

## Delta

- `+ FEAT-0003` `codebase release plan | prepare | tag`: versions from commits and the project graph, notes from commits and deliveries, release pull request, tags and forge release through adapters; publishing stays a task. Status: proposed.
- `+ CNV-0006` Codebase never publishes to a registry or deploys: those are tasks of a workflow.
