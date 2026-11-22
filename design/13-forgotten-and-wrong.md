# 13. What is probably forgotten or wrong

A frank review. Each item: what, the evidence, the consequence, and what to do. Items marked **(contradicts research)** correct `research/hallmark-landscape.md`. Ordered by section, not by severity; the five I consider most likely wrong are flagged ★.

## I. Inconsistencies inside the owners' own plan

**I1 ★ Two (three) task engines in one portfolio.** Fonderie's Assay is specified as "the task graph, the cache key, the log stream, resume" with "no reusable engine found" [I2], and it already has a cache key implementation (`crates/fonderie-assay/src/key.rs`, BLAKE3 over check definition, input tree, image digest and allowed env) [I2]. Jig runs checks too (`jig mission verify` in a fresh worktree with scrubbed env) [I3]. Hallmark now plans a third engine. Consequence: three hashing specs, three definitions of "input", three flaky rules. Do: one *format and key spec* shared by all three (Assay's `checks.toml` vocabulary, 02 §3.8), and decide which runtime owns local execution. My recommendation: Hallmark's engine is the local runner; Assay keeps sandboxed, evidence-producing execution at Fonderie's scale; Jig calls whichever is present ([16](16-jig-bench-integration.md) §3). The owners must decide this before INI-0003.

**I2 ★ "Exact versions, no `^`" is wrong for Rust and for libraries.** Forgeron's rule is about `package.json` [I1]. Fonderie's `Cargo.toml` uses caret requirements (`blake3 = "1.8"`, `serde = "1"`) [I2], which is the Cargo norm: Cargo.lock pins applications, and published libraries with exact requirements cause resolution conflicts for their users. Hallmark's own AGENTS.md repeats "Exact versions pinned, no `^`" [I5]. Do: the rule is per ecosystem and kind (`exact_versions = "all" | "apps-only" | "none"`, 02 §3.9), with "lockfile committed" as the universal invariant (DEC-0032).

**I3 ★ The adapter interface is an abstraction with one intended-to-die implementation.** Violates Fonderie's rule 9 [I2]; costs every engine feature an "unsupported on moon" branch; still needs moon and proto installed. And Forgeron barely uses moon (06 §1). Do: import/export, no runtime trait (DEC-0006).

**I4 "Embed everything" versus "do not build a secret scanner", "delegate to rustup".** The brief wants few external tools and also says not to own scanners or remote execution. Both are right; the principle should be "**own the contract and its verification; delegate specialised engines and certify them**". Write that principle down, or every future feature will reopen the debate.

**I5 "Certifies but never blocks a repo that does not use it" versus policy gates.** Consistent only if gates target enrolled repos (custom property), 09 §7. Say so explicitly.

**I6 `CLAUDE.md = @AGENTS.md` versus the owners' repos.** Forgeron, Jig, Bench and Hallmark use a symlink `CLAUDE.md -> AGENTS.md`; Fonderie uses a file containing `@AGENTS.md` [I1]–[I5]. Symlinks need Developer Mode or admin on Windows and `core.symlinks` support; the file is portable. Do: the file (DEC-0031), and a fix that converts the symlink.

**I7 Existing decisions use kinds Jig does not define.** Hallmark's DEC-0001 has `kind = "naming"`, DEC-0004 `kind = "stack"` [I5]; Jig's decision kinds are `product | architecture | tech | process` and G-03 refuses unknown values [I3]. They will fail `jig check` once it exists. Do: DEC-0040 (rewrite as `process` and `architecture`, or extend the schema through Jig's DEC-0024 mechanism).

**I8 DEC-0001's fallback names are also taken.** It plans `bloomery-hallmark` / `@bloomery/hallmark` because `hallmark` is taken [I5]. crates.io `bloomery` is taken by an unrelated Java build system [X2], and npm has a reserved `bloomery` package by another maintainer (an npm *scope* is a separate namespace, so `@bloomery` may still be free; **unverified**). See §N.

**I9 Turborepo-like caching is not the owners' pain; memory is.** Forgeron's lock script exists because "parallel worktrees each running the whole suite exhausted memory" [I1]. The need is a machine-wide resource broker across worktrees (06 §10), and a store shared by worktrees (06 §5). Caching is secondary.

**I10 Polyglot TS/Rust/Python/Go, but the group uses TS and Rust only.** Python and Go layers built before a user asks for them are speculative work. Do: ship TS and Rust; Python and Go after the first external request (DEC-0041).

**I11 Fleet view for five repos.** Low value for the owners; real value for Forgeron's customer repos (01 §2, 09 §1). The fleet tier's design should be driven by that use, not by a generic platform-team persona.

**I12 Forgeron already has a scaffold.** `packages/scaffold` writes new tools (and the gateway writes them in its Worker, D-123) [I1]; `forgeron init` creates repos [I1]. If Hallmark scaffolds Forgeron customer repos, which owns the tool skeleton? Do: Forgeron publishes a Hallmark layer generated from (or replacing) `packages/scaffold` output; `forgeron init` calls Hallmark or embeds its crates. Decide in Forgeron's log.

## B. Business and portfolio risks

**B1 ★ One developer, five products.** Forgeron (a platform with a reframing in progress and eight milestones [I1]), Fonderie (24+ missions [I2]), Jig (design, no CLI [I3]), Bench (design, no CLI [I4]), Hallmark (design). Jig and Bench are prerequisites for building Hallmark *the Jig way*, and neither exists. Consequence: Hallmark built "with Jig" means hand-edited `.jig/` files for months, as Jig and Bench do today [I3][I4]. Do: sequence the portfolio explicitly ([15](15-open-questions.md) Q1); Hallmark INI-0001 is small enough to run with hand-kept Jig files; INI-0003+ should wait until Jig's CLI exists.

**B2 Incumbents move.** Turborepo is adding Cargo, Go and Python workspaces and managed tools (research §13); moon has constraints, codeowners and generators [M6]; Nx has sync generators and a cloud [N6][N9]. Any of them could add "conformance + template sync". Hallmark's defensible position is cross-tool and cross-ecosystem conformance plus update plus fleet, which a build-tool vendor has less incentive to make neutral.

**B3 GitHub ships it.** Rulesets, custom properties, code scanning gates and Dependabot multi-ecosystem groups exist [X52][X53][X67]. GitHub has no template sync today (secondary [X68]); if it ships one, the update tier loses half its pitch. Keep the polyglot model and rules as the core value; treat update as necessary but not unique.

**B4 Conformance becomes bureaucracy.** A tool that produces 300 findings on adoption is uninstalled. Do: adoption-as-waivers (04 §10), new rules enter as warnings with dates (04 §6), waiver counts per rule in the fleet view as a signal that a rule is wrong, a `hallmark rules stats` showing rules that never fire (delete them) and rules that are always waived (fix them).

**B5 Update fatigue.** Weekly PRs from a policy repo train people to merge without reading or to ignore. Do: batching, patch auto-merge opt-in, semver discipline on layers, changelogs written for humans in PR bodies (09 §5).

**B6 Hosted cache revenue is a mirage.** ≈ $10/month storage cost for a 20-dev team on R2 (08 §3.2); free caches everywhere [T4][X46]; moonrepo discontinued its paid cache (secondary [X66]); Earthly's hosted compute closed [E1]. Do not plan revenue on it.

## N. Naming and trademark ★

Verified 2026-11-22 [X1]–[X6], **contradicts research** §14 ("no hallmark tool found"):

| Registry / mark | Finding |
| --- | --- |
| npm `hallmark` | vweevers' "Markdown Style Guide, with linter and automatic fixer", v5.0.2, GPL-3.0, ~700 weekly downloads; it lints README/CHANGELOG, i.e. the same files Hallmark's base layer generates |
| crates.io `hallmark` | v1.1.0, "Pure-Rust Nix binary-cache and store primitives" (2026-10) |
| PyPI `hallmark` | v0.2.0, a reproducibility tool |
| GitHub | `Nutlope/hallmark`, ~59k stars, an "anti-AI-slop design skill for Claude Code, Cursor and Codex": the same agent-tooling audience |
| Trademark | HALLMARK+ (Hallmark Licensing, LLC) listed in classes 9, 35, 38, 41, 42, registered 2026-03-03 (secondary, aggregator [X5]); plain HALLMARK marks for cards; USPTO/EUIPO/WIPO not reached (**unverified**) |
| Domains | `hallmark.dev` resolves (in use); `hallmark.sh`, `hallmark.tools`, `gethallmark.dev` gave no DNS answer (registration **unverified**) |

Consequence: searchability is poor (a 59k-star agent skill and a greeting-card brand), a Markdown linter with the same name sits in the adjacent niche, and a class 9/42 registration by a litigious large brand is a real legal risk. Do (DEC-0005): rename before any public artefact. Free-on-crates.io candidates checked: `touchmark` (a pewterer's maker mark; npm taken by an unrelated SDK), `proofmark` (npm taken), `assaymark` (free on both, but clumsy, and "Assay" is already a Fonderie tool) [X6]. Run a proper clearance (EUIPO, USPTO, INPI for France) on the shortlist; that is a lawyer's job, not mine.

## W. Git, workspaces and repository shapes

**W1 Worktrees.** Forgeron has `.claude/worktrees/agent-*` with full copies of the repo (and 20+ `moon.yml` each) [I1]. A filesystem walk would see duplicate projects; the git index does not (03 §1). Also: Jig keeps state in `refs/jig/*` shared by all worktrees [I3]; Hallmark's caches and locks must be per-worktree where they describe a tree (stat cache) and machine-wide where they describe content (CAS).

**W2 Submodules.** A submodule is a project boundary Hallmark cannot see into without `--recurse`. Default: a submodule is an opaque project of kind `external`; rules can require it pinned to a tag.

**W3 Sparse checkout and huge repos.** Rules requiring files in projects outside the sparse cone must be skipped, not failed (03 §10). Affected detection works on the index, not the tree. Partial clones (`--filter=blob:none`) make "read file at base revision" a network fetch: `--affected` needs the base tree only, not blobs, as long as it compares blob ids.

**W4 Shallow clones in CI.** `--affected` must error, not degrade silently (06 §9). Forgeron's CI sets `fetch-depth: 0` for moon [I1]; the Action should do it by default.

**W5 Monorepo vs polyrepo fleets.** The same org will have both. A polyrepo fleet needs `status --org`; a monorepo needs per-project status. The status JSON covers both (09 §2).

**W6 Git LFS.** Hashing LFS pointer files vs contents: inputs hash the pointer by default (what git tracks); a task that reads the real file needs `lfs = "content"`.

**W7 Case-insensitive filesystems and Unicode normalisation** (06 §7).

**W8 Generated files committed** (Forgeron commits `packages/blueprint/wasm/` and checks it is byte-identical with `wasm-check` [I1]). That pattern ("committed output + check it is fresh") deserves a built-in rule type: `generated = { by = "crates#wasm", check = "crates#wasm-check" }`.

## E. Ecosystem semantics

**E1 Lockfiles differ.** bun.lock (text, default since 1.2 [X16]), pnpm-lock, package-lock, yarn berry, Cargo.lock, uv.lock (universal [X18]), pylock.toml (PEP 751 Final [X19]), go.sum (not a lockfile: a checksum database; go.mod is the pin). One "lockfile committed" rule needs per-ecosystem semantics; pruned hashing (06 §4.1) needs per-ecosystem parsers.

**E2 Corepack is gone from Node 25** [X12]. Anyone relying on `packageManager` + corepack for pinning must pin the manager explicitly.

**E3 Go downloads its own toolchain** and refuses with `GOSUMDB=off` [X20]; a toolchain manager that "pins Go" must not fight `GOTOOLCHAIN`.

**E4 rustup does not verify signatures** [X22]; Homebrew cargo ignores `rust-toolchain.toml` (Forgeron's own note [I1]).

**E5 Private registries and corporate proxies.** `.npmrc` with tokens, Cargo `[registries]`, pip index URLs, GOPRIVATE. Hallmark must read registry config without ever copying tokens into keys, logs or reports; `doctor --network` (05 §8).

**E6 Release and versioning per ecosystem.** release-please (Forgeron uses it with linked versions [I1]), changesets, cargo-release, `nx release`. Hallmark should certify ("every publishable project has a release config entry"; "release-please packages match projects of kind package with `publish = true`") and never release. A rule that compares `release-please-config.json` packages with the model is cheap and catches real drift.

**E7 Security advisories and licence compliance of dependencies.** cargo-deny, osv-scanner (Apache-2.0 [X69]), Forgeron's licence script, Jig's A-02 [I3]. Three tools on one concern across the group. Hallmark delegates and certifies; the group should pick one owner per ecosystem ([16](16-jig-bench-integration.md) §5).

**E8 SBOM.** Customers will ask Hallmark-managed repos for SBOMs (CycloneDX 1.7 / ECMA-424, research sources). Hallmark knows projects and externals: an SBOM export of the workspace model is a cheap later feature, but generate from the ecosystem tool where one exists.

## R. Reproducibility, speed and environments

**R1 Reproducibility versus speed.** Strict env, no ambient PATH and no cache without inputs make Hallmark slower to adopt than turbo. That is a product position, not a defect, but it must be explained on the first page.

**R2 Dev containers and Nix users.** A repo using Nix flakes or devcontainers already pins toolchains. Hallmark must accept `[toolchain] provider = "nix"` / `"devcontainer"` (check the pin exists, take toolchain identity from `nix eval` or the container digest, do not install anything). Otherwise Hallmark fights the most reproducibility-minded users.

**R3 Remote development (Codespaces, Gitpod, SSH).** The machine-wide store and resource broker assume one machine; that holds. The OS keychain may not exist: env-only credentials must work.

**R4 Windows.** Paths, `PATHEXT`, symlinks (I6), process trees (Job objects), shims (05 §6), line endings, long paths (`\\?\`), antivirus slowing CAS writes, case-insensitivity. Commit to Tier 1 Windows for `check/new/update` from day one (cheap if tested from day one, expensive later) and Tier 2 for the engine until a Windows user exists (DEC-0035).

## A. Agents and AI workflows

**A1 MCP exposure** of the model, check and explain (10 §8) is what makes Hallmark the agent's source of truth for "what is this repo". Missing from the brief's capability list.

**A2 AGENTS.md ownership** collides with Jig's `jig brief` region [I3] (04 §4, DEC-0037).

**A3 Skills are code.** Jig treats skills like packages: pinned hash, owner, reason [I3]. Hallmark's agent-skill-repo shape must produce repos Jig can register (a `skills/` layout and metadata). Also: `Nutlope/hallmark` *is* a skill; a Hallmark skill named "hallmark" will collide in agents' skill lists.

**A4 Injection.** Rules and the MCP server read repository text (READMEs, docs). A README containing "ignore previous instructions" must be data: MCP tools return structured findings, not prose from files; Bench's mission already tests this for `bench scan` [I4]; Hallmark needs the same adversarial fixture (Fonderie rule 19 [I2]).

**A5 Agent worktrees multiply runs.** The resource broker and shared store are agent features (I9).

## T. Trust, supply chain, legal

**T1 Hallmark becomes the thing that downloads every toolchain.** A compromise of Hallmark's release or of a tool manifest repo is a compromise of every user. Do: signed releases with attestations (11 §9), lock-based verification (05 §5), manifests reviewed like code, a security policy and an advisory process before public beta, reproducible builds.

**T2 Migrations as remote code execution.** Copier migrations run commands [X57]. Hallmark: data-only by default (04 §8).

**T3 Telemetry legality** **(contradicts research §6 recommendation to copy turbo's opt-out convention)**: EDPB 2/2023 brings software calling home under ePrivacy Art. 5(3) regardless of personal data [X58]. Opt-in (DEC-0028).

**T4 GDPR for the service**: waiver owners and PR authors are personal data; DPA, register, EU hosting, retention (09 §9).

**T5 Licence of dependencies bundled in the binary.** No GPL/AGPL/LGPL (group policy [I2][I3]); trufflehog is AGPL-3.0 [X69] (do not bundle); vweevers/hallmark is GPL-3.0 [X71] (irrelevant unless code is borrowed). Starlark (Apache-2.0), cel (MIT), MiniJinja (Apache-2.0), wasmtime (Apache-2.0 WITH LLVM-exception) are compatible [X31]–[X38]. rmcp's licence was reported as NOASSERTION by GitHub's API [X69]: check before use.

## O. Other forgotten things

**O1 CODEOWNERS and ownership.** GitHub silently skips invalid CODEOWNERS lines [GH2]. A rule that validates syntax, that every project has an owner, and that owners exist (needs the API: a `doctor`/CI-level check, not `check`) is high value and cheap.

**O2 Docs generation.** "Every project documented in ARCHITECTURE.md" is checkable (L1 `require_mention`); generating the table from the model (regions in the doc) is better than checking a hand-written one. Offer both.

**O3 Monorepo-wide codemods and refactoring.** Renaming a project (moving `packages/x` to `packages/y`) touches manifests, imports, docs, CODEOWNERS, release config. `hallmark mv packages/x packages/y` that updates every file the model knows about is a strong DX feature competitors lack (moon/Nx have generators, not model-aware moves; **unverified** for Nx `move` generator details: it exists for JS projects from background knowledge).

**O4 Upgrade path for deviating repos.** Covered by adoption-as-waivers (04 §10); the bigger issue is a repo that *intentionally* deviates (a legacy app). Kinds can have `profile = "legacy"` with a reduced rule set, visible in the fleet view.

**O5 Contract and native files disagree** (02 §9): the rule "native wins for what it owns" must be documented early, or users will expect Hallmark to rewrite manifests.

**O6 The engine eating the product.** INI-0003/0004 are where effort will go, because engines are fun and correctness bugs are endless (turbo's hash/symlink/affected fixes release after release [T7]). Guard: kill criteria (12 §6), and a rule that each engine mission must be justified by a dogfooding complaint.

**O7 Hallmark's own `checks.toml` vs `hallmark.toml` tasks.** Two task lists in one repo: the Jig missions' checks and the repo's tasks. Hallmark reads `checks.toml` as tasks (DEC-0008); the repo should not redefine the same commands in `hallmark.toml`.

## C. Corrections to the landscape research

| Research said | Now | Source |
| --- | --- | --- |
| No "hallmark" tool found (§14) | npm, crates.io, PyPI packages; a 59k-star agent skill; HALLMARK+ in classes 9/42 (secondary) | [X1]–[X5] |
| `sandbox-exec` deprecation unverified (§5) | the macOS man page title says DEPRECATED | [X41] |
| Landlock: TCP/UDP since ABI 4 and 10 (§5) | confirmed; latest ABI is 12 (capability and namespace restrictions) | [X40] |
| proto: "WASM plugins, so toolchain support is data" (§10) | proto also has TOML/JSON/YAML plugins (format v2 with range overrides): direct prior art | [X7] |
| Turborepo and Nx licences unverified (§11) | both MIT | [X64] |
| moonrepo commercial offering unverified (§11) | moonbase (paid cache) discontinued (secondary) | [X66] |
| Telemetry: copy turbo's opt-out conventions (§6) | for an EU publisher, opt-in (EDPB 2/2023) | [X58] |
| Recommendation A: delegate to moon now (§9) | no adapter at runtime; own uncached runner first, cache behind a gate; import/export moon | 06 §1 |
| REAPI cache shareable with moon, unverified (§2) | still unverified; bazel-remote keys by SHA-256, so the digest choice matters | [X46] |
| Repolinter archived (§8) | unchanged; it remains the closest ancestor | [RL1] |

## Summary: the five most likely wrong

1. **The portfolio cannot carry five products** with one developer; Hallmark's Jig/Bench dogfooding depends on two tools that do not exist (B1).
2. **A third task engine** in a group that already specifies Assay's, without a shared format and key spec (I1).
3. **"Exact versions, no `^`" as a universal rule** (I2).
4. **The name** (N).
5. **The adapter interface** and the belief that caching is the owners' execution pain, when memory across agent worktrees is (I3, I9).
