+++
id = "RES-0004"
title = "release-please: its size, the part a Forgeron repository uses, and what a rewrite would cost"
status = "current"
kind = "study"
checked = "2026-12-07"
feeds = ["DEC-0083", "DEC-0088"]
+++

## Question

Can Codebase rewrite release-please, with agents doing the work, or should it run release-please as an engine? How large is it, and how much of it does a Forgeron repository use?

## Findings

Measured on a shallow clone of `googleapis/release-please`, default branch, commit `818e766791348adde830353b4f518a635a391ff7` (committed 2026-12-04), package version 17.12.0, licence Apache-2.0. Line counts are `wc -l` over `*.ts` files, so they include comments and blank lines.

| Part | Lines |
| --- | --- |
| `src/` (all TypeScript) | 21,948 |
| `test/` (all TypeScript, fixtures in other formats not counted) | 31,521 |
| `src/strategies/` (31 release types: node, rust, python, java, go, php, ruby, dart, helm, terraform, bazel…) | 4,470 |
| `src/updaters/` (the files each ecosystem rewrites: `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, XML, YAML…) | 3,380 |
| `src/plugins/` (workspaces of node, cargo, maven; linked versions; group priority; merge) | 2,688 |
| `src/versioning-strategies/` (default, prerelease, always-bump-*, java snapshots…) | 798 |
| `src/manifest.ts` (the monorepo driver) | 1,848 |
| `src/github.ts` + `src/github-api.ts` (the forge) | 2,059 |
| The subset a Node + Rust monorepo uses: strategies node, rust, simple and base; plugins node-workspace, cargo-workspace, workspace, linked-versions, merge; the node and rust updaters; changelog; default and prerelease versioning; manifest; GitHub; version, commit and pull-request models | 8,841 |

It has 31 runtime dependencies in `package.json`, among them the Octokit clients, `@conventional-commits/parser`, `conventional-changelog-writer`, `semver`, two YAML parsers, an XML DOM and `jsonpath-plus`.

How stackforge uses it (`release-please-config.json`, `.release-please-manifest.json`, `.github/workflows/release.yml`, stackforge main on 2026-12-07): release type `node`, six packages (the root and five components), one `linked-versions` plugin grouping five components, component tags, `bump-minor-pre-major`, through `googleapis/release-please-action@v4`; later jobs read its outputs `release_created`, `releases_created` and `tag_name`. Neither codebase nor minifactory uses it: both release by a pushed `v*` tag or a published GitHub release.

What this means (deduction, not measured):

- The code a Forgeron repository uses is about 40 % of `src/`. The value of release-please is less in that code than in its 31,521 lines of tests, which encode years of edge cases: release pull requests kept stable while commits arrive, prereleases, linked and independent versions, lockfiles per ecosystem, tag formats.
- A rewrite by agents of the subset is feasible in Rust, with the tests ported as fixtures (Apache-2.0 allows it, with the notice kept). The cost is several missions of medium to large size; the risk is the edge cases nobody ported.
- release-please can run as an engine today: it has a CLI with `release-pr` and `github-release` commands and a dry-run mode, and its configuration is a JSON file that Codebase can render from its model of the repository.
- Codebase already holds what release-please cannot see: the graph of projects and their kinds, the Conventional Commit check, and the deliveries and missions of `work/`. Planning a release from that model is new value; rewriting the forge calls and the per-ecosystem file updaters is not.

## Sources

- `googleapis/release-please`, https://github.com/googleapis/release-please, commit 818e766, read 2026-12-07.
- stackforge `release-please-config.json`, `.release-please-manifest.json`, `.github/workflows/release.yml`, main, read 2026-12-07.
- Codebase `design/01-vision-scope.md` §3, `design/13-forgotten-and-wrong.md` §E6, `design/16-repository-infrastructure-map.md` F5.
