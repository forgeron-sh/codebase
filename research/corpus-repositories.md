# The repositories of the differential corpus

Survey for MIS-0057 (C1): the public repositories `cargo xtask corpus` replays every week, with and without the task cache (`docs/corpus.md`). Each is pinned in `tests/corpus/<name>/corpus.toml` by its clone URL, a full commit id (`start`) and the ids of the commits that follow it on the first-parent history of its default branch, listed, never computed at run time. Its overlay (`tests/corpus/<name>/overlay/codebase.toml`) is written for the corpus; nothing of the repository is vendored.

Surveyed on 2026-12-04 by the coder of MIS-0057, from the repositories themselves (cloned over HTTPS with `git clone --filter=blob:none`): the licence is the one the licence files of the repository state at the pinned commit, read there, and `cargo xtask corpus` checks at every run that those files are still in the commit; the ecosystems are the manifests and lockfiles at that commit. The GitHub API was not reachable from the session that wrote this, so nothing here comes from it.

## Rules (C1)

- Public, under a permissive licence: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, 0BSD, Unlicense or Zlib (an `OR` expression passes when one alternative does). `cargo xtask corpus --check-manifests` refuses any other.
- A committed lockfile (`package-lock.json`, `Cargo.lock`): the overlay installs with `npm ci` and builds with `cargo --locked`, so that two runs at one commit use the same dependencies, and the lockfile is in every key.
- No secret, no service, no GPU, nothing a GitHub-hosted Linux runner does not have (the tools of `docs/corpus.md`): a build and tests that run offline once the dependencies are fetched.
- Small enough that the whole corpus fits the weekly budget (S8 in the mission's Log).
- The mix: TypeScript or JavaScript with npm, Rust with Cargo, at least 3 with both, at least 3 with several projects and dependencies between them (`dep_projects`, `--affected` through manifests).

## The corpus

| Repository | Clone URL | Pinned commit (`start`) | Licence | Source of the licence | Ecosystems | Several projects | Why |
| --- | --- | --- | --- | --- | --- | --- | --- |
| commander.js | https://github.com/tj/commander.js.git | `2e76741f46de787518b2ce321d0ab4d02d1501e3` | MIT | `LICENSE` at the pinned commit | npm | no | A JavaScript library with TypeScript typings: tests by node --test, type checks by tsc and tsd, a packed tarball as the build output. |
| fd | https://github.com/sharkdp/fd.git | `da7064fdb2b66c9eefadfa7202e9d50bbfd9c9f0` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` at the pinned commit | cargo | no | A Rust binary with integration tests that create file trees, and dependency updates by dependabot among its commits. |
| hyperfine | https://github.com/sharkdp/hyperfine.git | `25b0b54a5d67baa41916a978a61a2b3e8396e259` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` at the pinned commit | cargo | no | A Rust binary with a build script that generates shell completions, and features added in its commits. |
| markdown-it | https://github.com/markdown-it/markdown-it.git | `3c51991c32aaa2b002a52c009334ebe5752c84b3` | MIT | `LICENSE` at the pinned commit | npm | no | A TypeScript library bundled by vite and rolldown into dist/, with CommonMark spec tests on the sources and tests of the build itself. |
| marked | https://github.com/markedjs/marked.git | `6d51a1b6759b259672cbc94e0d3a2c0178670b56` | MIT AND BSD-3-Clause | `LICENSE` at the pinned commit | npm | no | A TypeScript library bundled by esbuild and dts-bundle-generator into lib/, with spec and unit tests that load the build. |
| mdx | https://github.com/mdx-js/mdx.git | `cdc324737b8522f70478bd81d5a9b952bc94ea2d` | MIT | `license` at the pinned commit | npm | yes | An npm workspace of nine packages that depend on each other (dep_projects through workspace manifests), each tested on its own, and a docs bundle built by esbuild from them. |
| ripgrep | https://github.com/BurntSushi/ripgrep.git | `0856f3971e9f0bd987282dfec64494e9e03e860d` | Unlicense OR MIT | `COPYING`, `LICENSE-MIT`, `UNLICENSE` at the pinned commit | cargo | yes | A Rust workspace of nine crates with path dependencies (dep_projects, --affected through manifests), a binary, a dependency update and a release in its commits. |
| sd | https://github.com/chmln/sd.git | `25c4aac1a8f588abd0d0f93d58ff12c4c497ecde` | MIT | `LICENSE` at the pinned commit | cargo | no | A Rust binary that its replayed commits split into a library crate and a binary crate of one workspace (projects appear between two commits). |
| toml | https://github.com/toml-rs/toml.git | `59f68fa17235a1f0458b5c7058f9f642575746a9` | MIT OR Apache-2.0 | `LICENSE-MIT`, `LICENSE-APACHE` at the pinned commit | cargo | yes | A Cargo workspace of library crates that depend on each other by path, with snapshot tests over many fixture files. |
| tree-sitter-bash | https://github.com/tree-sitter/tree-sitter-bash.git | `b930fed16910a74c230e09ea5b97f671448d2116` | MIT | `LICENSE` at the pinned commit | npm, cargo | no | A tree-sitter grammar with a large external scanner, a grammar fix and a regenerated parser among CI-only commits (hits). |
| tree-sitter-css | https://github.com/tree-sitter/tree-sitter-css.git | `a1ca8a4921d13130f3b15118e0112da882f835ea` | MIT | `LICENSE` at the pinned commit | npm, cargo | no | A tree-sitter grammar with an external scanner, regenerated for a new ABI in its commits. |
| tree-sitter-json | https://github.com/tree-sitter/tree-sitter-json.git | `46aa487b3ade14b7b05ef92507fdaa3915a662a3` | MIT | `LICENSE` at the pinned commit | npm, cargo | no | A tree-sitter grammar: a generated C parser compiled for Node by node-gyp and for Rust by cc, with a grammar change and CI-only commits (hits). |
| tree-sitter-regex | https://github.com/tree-sitter/tree-sitter-regex.git | `14e8b652612f9371a68e304b84861b55225ceae0` | MIT | `LICENSE` at the pinned commit | npm, cargo | no | A tree-sitter grammar with bindings updated and the parser regenerated in its commits. |
| tree-sitter-typescript | https://github.com/tree-sitter/tree-sitter-typescript.git | `f975a621f4e7f532fe322e13c4f79495e0a7b2e7` | MIT | `LICENSE` at the pinned commit | npm, cargo | no | A tree-sitter repository of two grammars (TypeScript and TSX) sharing a common file, each with its own parser. |
| uuid | https://github.com/uuidjs/uuid.git | `993ff7b64a289ef7f921ccafc8bb98ef9461d214` | MIT | `LICENSE.md` at the pinned commit | npm | no | A TypeScript library built by tsc into two output trees and tested from the build, with source fixes and documentation-only commits (hits). |

15 repositories: 5 TypeScript or JavaScript with npm, 5 Rust with Cargo, 5 with both (the tree-sitter grammars: a generated C parser with a Node binding compiled by node-gyp and a Rust binding compiled by `cc`), 3 with several projects that depend on each other (ripgrep and toml through Cargo path dependencies, mdx through npm workspace dependencies; sd becomes a workspace of two crates in its replayed commits but starts as one package). Each replays the 5 commits that follow its pinned one: the commit ids are in its `corpus.toml`.

## Candidates left out

| Candidate | Why not |
| --- | --- |
| sindresorhus/slugify, lukeed/kleur, developit/mitt | no committed lockfile: `npm install` would resolve the dependencies at each run, outside every key |
| remarkjs/remark, micromark/micromark, rehypejs/rehype | npm workspaces of packages that depend on each other, but `package-lock=false` in `.npmrc`: no lockfile |
| google/zx | its build chains five generator scripts (versions, code, vendored bundles, types, tests) whose outputs were not audited for this survey; replaced by markdown-it, whose build is one script into `dist/` |
| dtolnay/thiserror, rust-random/rand | Rust workspaces with path dependencies but no committed `Cargo.lock` |
| tree-sitter-grammars/tree-sitter-toml | its last six first-parent commits start before `Cargo.lock` was committed (`cargo --locked` fails); replaced by tree-sitter-bash |
| crate-ci/typos, clap-rs/clap | Rust workspaces with a lockfile, but large builds for the weekly budget; kept as replacements |
| repositories that use pnpm or yarn (zod, vitest, hono's middleware, napi-rs) | another package manager on the runner for no new case: their lockfiles are read by the key as npm's are (`docs/plan.md`), and npm already covers it |

## Adding or replacing a repository

`docs/corpus.md` ("Adding a repository") says how: a directory under `tests/corpus/`, its `corpus.toml`, its overlay, a line in the table above, and `cargo xtask corpus --check-manifests` then `cargo xtask corpus --only <name>` before the change is merged.
