# Codebase: landscape of repository tools, and the build-vs-delegate question for execution

Accessed: 2026-11-22. Method: official docs, spec repos, release pages and advisories, fetched on that date. Anything not confirmed from a primary page is marked **unverified**. Secondary sources are labelled **(secondary)**. Effort estimates are my own reasoning, not sourced facts.

## Résumé (français)

- **Le vrai trou du marché** est la conformité et la flotte au niveau du dépôt : aucun outil trouvé ne combine « fichiers requis par type de projet + règles de dépendances entre types + licences par dossier + documentation de chaque projet + toolchains épinglées + absence de secrets » dans un contrat unique, avec vue d'ensemble d'une organisation. Repolinter, le plus proche, est **archivé depuis le 2026-02-06**. OpenSSF Scorecard note un dépôt à la fois, sans gating intégré. Copier/cruft font l'update de gabarit mais pas la conformité.
- **Posséder l'exécution est le choix le plus coûteux et le moins différenciant.** Turborepo, Nx, moon, Bazel, Buck2 et Pants existent et sont gratuits ou presque. Turborepo ajoute en ce moment des workspaces Cargo, Go et Python (expérimental), donc la frontière « JS seulement » bouge.
- **Recommandation** : option A maintenant (déléguer à moon + proto via un adaptateur), avec un contrat qui déclare tâches, inputs, outputs, env, deps et tags dès le départ pour garder l'option C (runner minimal + cache local) ouverte. Ne pas faire D (moteur complet).
- **Si un jour cache distant** : parler REAPI v2 (le protocole de Bazel). moon le parle déjà, `bazel-remote` est Apache-2.0, c'est le seul protocole multi-éditeurs. Le protocole HTTP de Turborepo et l'API OpenAPI de Nx sont propres à chaque outil.
- **Sécurité du cache** : l'incident CREEP (CVE-2025-36852, Nx) montre que le danger n'est pas le hash mais la confiance : une branche de PR peut empoisonner le cache partagé. Il faut des écritures réservées aux branches de confiance. Un second CVE (CVE-2026-71476) concerne l'extraction d'archives du cache distant (zip-slip).
- **Sandbox** : réaliste sur Linux (Landlock, ou bubblewrap), pas sur macOS pour une petite équipe. Sans sandbox, il faut dire honnêtement que le cache fait confiance aux inputs déclarés (comme Turborepo, moon et Nx).
- **Feuille de route** : conformité + scaffold d'abord (tier 1), update + flotte (tier 2), adaptateur d'exécution (tier 3). Runner propre, cache distant et bot CI ne viennent qu'après, sous conditions.
- **Concurrence sur le nom** : aucun outil « codebase » trouvé par recherche web (non exhaustif, à vérifier avant dépôt de marque).
- **Questions ouvertes** : voir la section finale (périmètre « repos Bloomery seulement » ou public, licence, hébergement de la flotte, GitHub seulement ou aussi GitLab).

---

## 0. Where this file lives

The brief first said `docs/research/` in the Forgeron repo, then redirected the output to `/Users/elydelva/Developer/Profesional/codebase/research/`. Nothing was written under the Forgeron repo. For reference, Forgeron's convention for this kind of note is `docs/spikes/` (for example `runtime-landscape.md`, which uses the same dated, URL-per-claim, "unverified" style); there was no `docs/research/` there.

## 1. Feature matrix

Legend: **Y** yes, **P** partial / experimental / paid-only, **N** no or not found, **?** unverified (page not reached or silent). Footnote numbers point to section 12.

| Capability | Turborepo | Nx | moon + proto | Bazel | Buck2 | Pants | Please | Rush | Lage | mise | Nix/devenv | Dagger | just/Task/make |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Task graph | Y [T1] | Y [N1] | Y [M1] | Y (action graph) [B1] | Y [BK1] | Y [P1] | Y (build graph) | Y | ? | P (task deps) [MI1] | P (devenv tasks) [D1] | Y (DAG of functions) [DG1] | P (deps only) |
| Affected detection | Y `--affected`, per package by default, per task input behind a future flag [T2] | Y, per task since Nx 24-era docs; legacy per project [N2] | Y (VCS-based; details not read) | Y via query / not first-class ? | ? | ? | ? | Y ? | ? | N | N | N | N |
| Local cache | Y [T3] | Y [N3] | Y [M2] | Y [B2] | Y (REAPI design) [BK1] | Y [P1] | Y (hermetic steps) [PL1] | Y [R1] | ? | P (skip if fresh; cache model not documented on page read) [MI1] | P (eval cache only) [D1] | Y [DG1] | N |
| Remote cache | Y, HTTP, OpenAPI [T4][T5] | Y, Nx Cloud or self-hosted OpenAPI [N3][N4] | Y, REAPI v2 [M3] | Y, HTTP and gRPC [B2] | Y, REAPI [RA1] | Y, REAPI client [RA1] | Y, REAPI client [RA1] | Y, Azure or S3 plugins [R1] | ? | N | P (Nix binary caches, not read) | P (shared engine) [DG1] | N |
| Remote execution | N | P (Nx Cloud agents, DTE) [N5] | N (distribution mentioned in README, not read) [M4] | Y, REAPI [RA1] | Y [RA1] | Y [RA1] | Y [RA1] | N | N | N | N | P (remote engine) [DG1] | N |
| Sandboxing / hermeticity | N; env filtering only (strict mode) [T6] | N; page read silent [N3] | N found | Y, per OS [B3][B4] | ? | Y, "hermetic" claim [P1] | Y, "hermetic" claim [PL1] | N | N | N | Y (Linux default) [NX1] | Y, containers [DG1] | N |
| Toolchain management | P, new managed tools and `turbo setup` (release notes only) [T7] | N | Y, proto, WASM plugins [M5][PR1] | Y, via Bzlmod rules [B5] | P (toolchains not all open) [BK1] | Y, hermetic [P1] | ? | N | N | Y [MI1] | Y [NX1][D1] | P | N |
| Watch mode | Y, `turbo watch`, cache write experimental [T8] | Y ? | ? | N (external tools) | ? | ? | ? | N | ? | ? | N | N | N |
| CI sharding / distribution | N | Y, Nx Cloud DTE [N5] | P, "action distribution" (README claim) [M4] | Y, REAPI farm [RA1] | Y | Y | Y | N | N | N | N | P | N |
| Flaky-test handling | N found | P, flaky detection linked from DTE page, details not read (404 on the dedicated page) [N5] | Y, flakiness retries (README claim) [M4] | Y, `--flaky_test_attempts` [B6] | ? | ? | ? | N | N | N | N | N | N |
| Telemetry / analytics | Y, anonymous, opt-out documented [T9] | Y (Nx Cloud) | Y, on by default, opt-out in config [M6] | N found | ? | ? | ? | ? | ? | ? | ? | P (Dagger Cloud) | N |
| Scaffolding / generators | Y `turbo gen` [T9] | Y generators | Y, templates from local, git or npm [M6] | N | N | P (tailor) ? | N | N | N | N | N | N | N |
| Template updates (existing repos) | N | P, `nx migrate` / sync generators keep files in sync [N6] | N found | N | N | N | N | N | N | N | N | N | N |
| Conformance / policy checks | P, `turbo boundaries` with tags [T10] | P, module boundaries (lint) and `nx sync:check` [N6] | Y, layer and tag constraints [M6] | P (visibility, per target) ? | ? | ? | ? | N | N | N | N | N | N |
| Fleet-wide view | N | P (Nx Cloud org view; **unverified** detail) | N | N | N | N | N | N | N | N | N | N | N |
| Release / versioning | N | Y `nx release`, incl. Rust crates and Docker [N7] | N | N | N | N | N | N | N | N | N | N | N |
| Dependency updates | N | P (`nx migrate`, own packages only) | N | N | N | N | N | N | N | N | N | N | N |

Notes on the matrix:
- Cells marked "?" were not confirmed on the page I read. I preferred a "?" to a guess.
- Pants, Buck2, Please remote-execution client status comes from the REAPI repository's client list [RA1]. The list names Bazel, Buck2, BuildStream, Justbuild, Pants, Please, recc, Reclient and Siso as clients.
- "Fleet-wide view": none of the execution tools offer one across many repositories. That is the gap Codebase targets (section 8).

## 2. Remote cache protocols

| Protocol | Who defines it | Open? | Shape | Auth in the spec | Implementers found |
|---|---|---|---|---|---|
| REAPI v2 (Bazel Remote Execution API) | Bazel community repo, Apache-2.0 [RA1] | Yes | gRPC: ActionCache, ContentAddressableStorage, Capabilities, ByteStream. Also Remote Asset and Remote Logstream APIs [RA1] | Transport level (TLS, tokens), not defined by the API | Servers: bazel-remote (Apache-2.0, cache only), Buildbarn (Apache-2.0), Buildfarm, BuildGrid, BuildBuddy (MIT core plus commercial), EngFlow, NativeLink, Justbuild, others [RA1]. Clients: Bazel, Buck2, Pants, Please, Justbuild, Siso, recc, Reclient, BuildStream, **moon** [M3] |
| Bazel simple HTTP cache | Bazel docs [B2] | Yes | `GET`/`PUT` on `/ac/<key>` and `/cas/<key>` over HTTP/1.1 | Basic auth in URL (use HTTPS) | nginx WebDAV, bazel-remote, GCS, S3-like stores [B2]; bazel-remote also serves it [BR1] |
| Turborepo Remote Cache API | Vercel, OpenAPI spec [T5] | Yes (spec published, v8 endpoints supported by current turbo) [T4] | `HEAD/GET/PUT /artifacts/{hash}`, `POST /artifacts` (batch query), `GET /artifacts/status`, `POST /artifacts/events` | Bearer token; token format left to implementer [T5] | Vercel managed cache; community servers such as `ducktors/turborepo-remote-cache` (MIT) [T11] |
| Nx custom remote cache | Nx, OpenAPI spec (self-hosted since Nx 20.8) (secondary: search summary of Nx docs) | Spec yes; client behaviour tied to Nx | Tar archives over HTTP; env vars `NX_SELF_HOSTED_REMOTE_CACHE_SERVER` and access token (secondary) | Bearer token | Community servers (secondary). Nx's own bucket plugins (`@nx/s3-cache`, `gcs`, `azure`, `shared-fs`) are **deprecated since 2026-05-21** and cannot be patched for CREEP, per the Nx advisory summary (secondary: search result; I did not open the Nx page for the deprecation date) |

Implications for Codebase:
1. **REAPI is the only protocol shared by several unrelated clients and servers.** A Codebase runner that speaks REAPI's ActionCache + CAS (not execution) can use bazel-remote or BuildBuddy today. moon already does this, which proves it works for a non-Bazel tool [M3].
2. REAPI cache-only is a small subset (ActionResult, CAS blobs, Capabilities, ByteStream). Implementing the client subset is a real piece of work (my estimate: 2 to 4 weeks for a competent Rust developer, mostly gRPC plumbing and digest handling), but far less than inventing a protocol plus a server.
3. Turborepo's API is simpler (plain HTTP, one blob per hash) and would be trivially easy to speak, but it locks the user to a server ecosystem built for turbo, and a hash is a single opaque key: no separation of the action result from the content store, so no cross-task dedup.
4. Speaking REAPI also means the cache can be shared with moon during an A-to-C migration, if both use the same digest function and action-key conventions (they will not by default: the action key is computed by each tool; sharing the CAS is possible, sharing the AC entries is not). **Unverified** in practice.

## 3. Cache correctness pitfalls

What the primary docs say, per tool:

- **Inputs.** Turborepo hashes all git-tracked files in the package unless `inputs` is set, plus `package.json`, `turbo.json` and the lockfile; undeclared inputs do not affect the hash and so produce stale hits [T3][T12]. moon's default input is greedy (`**/*`) minus VCS-ignored files and outputs, and the docs advise explicit inputs and checking hash manifests [M2]. Rush warns that misconfigured inputs or outputs restore wrong results and suggests an audit plugin [R1]. Nx's docs state that a task omitting a file it reads will not be selected as affected when that file changes [N2].
- **Outputs.** Turborepo caches only declared `outputs`; a task with none caches logs only [T12]. Missing restored files usually mean an incomplete declaration [T3].
- **Environment variables.** Turborepo's default `strict` env mode exposes only declared variables (plus PATH, SHELL, SYSTEMROOT); `loose` exposes everything and the docs warn that it can restore outputs built with the wrong variables [T6][T12]. `passThroughEnv` is available at runtime but not hashed, so changing it does not invalidate the cache [T12]. moon hashes only variables listed in `env` [M2]. Bazel: variables outside `--action_env` are untracked [B2]. The Rust support in Turborepo requires build-script variables to be declared in `env` [T13].
- **Lockfile and toolchain in the key.** Turborepo hashes the lockfile (global and per package) [T3]. moon hashes the toolchain version, plus `package.json` dependencies for Node tasks, with an `optimization` setting that trades accuracy (lockfile) for speed (manifest ranges) [M2][M6]. Nx hashes OS and CPU architecture and external dependency versions [N3]. Turborepo's own .NET guide tells users to pin the SDK in `global.json` and list it in `globalDependencies`, because turbo does not detect it [T14]: **toolchain version in the key is a manual step for non-JS languages in turbo**.
- **Non-determinism.** Turborepo explicitly assumes determinism [T3]. Bazel lists the usual sources: embedded timestamps or build IDs, host-specific binaries and absolute paths, and writing into the source tree [B1].
- **Concurrent writers and mid-build edits.** Bazel documents that a file changing during a build can lead to invalid results being uploaded and offers a guard flag [B2]. Turborepo hashes outputs and symlinks only within the repo boundary, and recent release notes list symlink and directory-link hashing fixes [T7].
- **Symlinks.** Recent Turborepo releases (v2.11.11 and v2.11.12) hardened hashing around symlinks and directory links [T7]. This shows it was a live bug class, not a theoretical one.
- **Cache poisoning and trust.**
  - Bazel: anyone with write access can alter what is served; restrict writes (for example CI only); recovery is clearing the cache [B2].
  - Turborepo: optional HMAC-SHA256 signing of artifacts; unsigned or failing artifacts are treated as misses [T4]. Note that signing proves who uploaded an artifact, not that the build behind it was honest.
  - Nx **CREEP (CVE-2025-36852)**: a race in which the first branch to upload an artifact for a given source state wins the cache slot; a pull-request author can create a branch whose build uploads first, and the poisoned artifact passes integrity checks because it was bad before hashing and upload. The mitigation Nx describes is branch-scoped write isolation: trusted branches write the shared cache, feature branches write isolated ones, all can read [N8]. Nx scored it 9.4 critical; NVD/Tenable numbers differ (secondary summary).
  - Nx **CVE-2026-71476** (secondary: search-result summary of NVD and the GitLab advisory DB; fixed in Nx 22.7.7 and 23.0.2): a self-hosted HTTP remote cache could return a tar archive that escapes the extraction directory. Lesson: **the client must treat the cache server as untrusted and extract safely**, even in a trusted network.
- **Sandbox as the structural answer.** Bazel's hermeticity page defines the target state (inputs identified by content hash, tools managed like source, no host dependence) [B1]. Short of that, caches built on declared inputs are only as correct as the declarations.

What this means for Codebase: any runner that caches must (a) default to strict env, (b) hash the toolchain identity and lockfile, (c) offer a "verify" mode that re-runs a sample of cache hits and compares outputs, (d) never extract archives without path checks, (e) give remote writes only to trusted refs. None of these is exotic, but item (c) is not offered by the tools I read (**not found**, which is not proof of absence).

## 4. Affected detection and task-graph semantics

| Tool | How affected is computed | Known failure modes (documented) |
|---|---|---|
| Turborepo | `--affected` = `--filter=...[main...HEAD]`; per package by default, per task `inputs` with `futureFlags.affectedUsingTaskInputs`; base/head via `TURBO_SCM_BASE/HEAD` [T2] | Shallow checkouts make every package count as changed [T2]. Release notes through v2.11.12 list repeated affected-detection fixes around lockfiles, `globalDependencies` and `.gitattributes` [T7], so the area is still moving |
| Nx | Git diff between base and head; selects tasks whose declared inputs include a changed file, plus tasks that read their outputs. Task-based since Nx 24-era docs; legacy project-based mode kept [N2] | Shallow clones; lockfile changes affect everything unless `projectsAffectedByDependencyUpdates: "auto"`; undeclared inputs/outputs hide dependencies; a broad change selects most tasks [N2] |
| moon | VCS-based on declared inputs; details not read | **unverified** |
| Bazel | Not a built-in "affected"; reverse-dependency queries over the target graph (**unverified** here) | n/a |

Cross-language edges, the hard part for Codebase:
- **Turborepo (stable path):** the user wraps each non-JS project in a `package.json` and keeps a manual workspace dependency matching the language-native one (for .NET: `ProjectReference` plus a `package.json` dependency); the docs state turbo does not read `.csproj` and the two must be kept in sync by hand [T14]. **Turborepo (experimental):** Cargo workspaces become packages with edges inferred from crate dependencies; the page says nothing about edges between Rust crates and JS packages; Go and Python integrations are also experimental [T13][T14].
- **moon:** explicit `dependsOn` plus implicit edges "found by scanning, depending on language"; the page does not say how, so inference per language is **unverified** [M7].
- **Nx:** infers from source code, installed dependencies and TypeScript config; the page does not list languages [N1]. Plugins add projects.
- **Pants:** infers dependencies from source analysis for the languages it supports (Python, Go, Java, Scala, Kotlin, Shell) [P1].
- **Bazel/Buck2:** explicit in build files; correctness comes from declaring everything, which is the cost.

Design implication: Codebase's `codebase.toml` already knows project kinds. A cross-language edge is just an explicit edge between two project ids, and the user can declare it once. A `check` rule that compares the declared edge to what `Cargo.toml` / `package.json` / `pyproject.toml` / `go.mod` say is a real, cheap, differentiating feature (it is exactly the manual-sync problem turbo documents [T14]). It does not require owning execution.

## 5. Sandboxing and hermeticity: what is realistic

| Mechanism | Platform | What it gives | Cost / limits | Source |
|---|---|---|---|---|
| Bazel linux-sandbox | Linux | namespaces (user, mount, PID, network, IPC), read-only FS except the sandbox dir | Not usable inside another sandbox; Docker needs privileges; some hosts restrict user namespaces; sandboxing disables a tool's own cache; "rarely more than a few percent slower" on Linux | [B3] |
| Bazel processwrapper-sandbox | POSIX | symlink tree of declared inputs; catches undeclared inputs and stray outputs | no kernel isolation | [B3] |
| Bazel darwin-sandbox | macOS | roughly same isolation, via Apple `sandbox-exec` | Per-OS cost not quantified on the page | [B3] |
| `sandbox-exec` status | macOS | n/a | "Deprecated, undocumented profile language" is from my own background knowledge, **unverified** against an Apple primary source in this session (the Apple page fetched returned no usable content) | n/a |
| Landlock | Linux 5.13+ | unprivileged self-restriction of filesystem (and TCP/UDP since ABI 4 and 10) | Needs kernel config and LSM list; cannot restrict some operations (stat, chdir, chmod); max 16 layers; irreversible once applied | [LL1] |
| bubblewrap | Linux | namespaces-based sandbox | **not fetched, unverified** | n/a |
| Nix sandbox | Linux, macOS | build isolation for derivations | Default on for Linux, off elsewhere; builds under separate build users as root | [NX1] |
| Dagger containers | Any with a container runtime | sandboxed functions, shared cache model | requires an engine; docs read are for a 1.0-beta | [DG1] |

Realistic for a small team: **no sandbox in the first runner**, but be honest about it (the tools that ship caching without one, Turborepo, Nx and moon, all document "declare your inputs"). A cheap, valuable middle ground that I would consider later: an opt-in Linux-only "trace mode" using Landlock in a CI job that reports files read outside declared inputs (a detector, not a guarantee). Rush ships a similar idea as a plugin (audit of files not part of the cache key) [R1]. On macOS, rely on the detector in CI (Linux) rather than local isolation.

## 6. CI distribution, flaky tests, telemetry

- **Distribution.** Nx Cloud spreads tasks across worker machines with dynamic task packing and an Atomizer for splitting e2e suites; billed by machine-minutes; Hobby and Team plans cap concurrent workers at 25 [N5][N9]. Bazel/Buck2/Pants/Please do it through REAPI farms (Buildbarn, Buildfarm, BuildBuddy, EngFlow, NativeLink...) [RA1]. Turborepo has no distribution feature in anything I read.
- **Flaky tests.** Bazel retries (`--flaky_test_attempts`, default 1, 3 for tests marked flaky, max 10); a test passing on retry is reported FLAKY but counts as passed [B6]. moon's README claims flakiness detection with retries [M4]. Nx links flaky-task reruns on another worker from its DTE page but I could not read the dedicated page (404) [N5]. Nx also documents Self-Healing CI: AI proposes fixes for CI failures, may auto-commit high-confidence ones for designated tasks; needs Nx Cloud and a `fix-ci` step [N10]. Develocity and BuildBuddy test analytics: **not verified** in this session (the Develocity page redirected and was not re-fetched).
- **Telemetry conventions.** Turborepo: anonymous, randomised ID; records commands, version, CPU count, OS, CI flag, workspace count; does not record task or package names, flags, env or paths; opt-out by `turbo telemetry disable`, `TURBO_TELEMETRY_DISABLED=1` or `DO_NOT_TRACK=1`; `TURBO_TELEMETRY_DEBUG=1` shows what is sent [T9]. moon: on by default, `telemetry: false` in workspace config [M6]. Convention to copy: honour `DO_NOT_TRACK`, document the payload, provide a debug dump.

## 7. Release/versioning and dependency updates (adjacent surface)

- `nx release` does versioning, changelog and publish; supports conventional commits or version plan files; covers npm, Rust crates (crates.io via Cargo) and Docker images; dry-run recommended [N7].
- release-please: PR-based, Conventional Commits, many strategies (Node, Python, Rust, Go, Terraform, Helm, "simple" version file, and more); manifest mode for monorepos; Rust workspaces need manifest mode plus cargo-workspace plugin [RP1].
- changesets: contributor-written intent files, monorepo-first; repo is JS-based, so likely JS-centric (page does not say outright) [CS1].
- Renovate: org-level shared presets via a `renovate-config` repo (or a `.github` repo file), consumed with `extends`; presets are not limited to update rules [RN1]. Dependabot: **not fetched, unverified**.
- Codebase angle: it should **not** reimplement either. It can check that a release mechanism and a dependency-update config exist per project kind and point at the org preset (a "required files" plus "required content" rule).

## 8. The fleet and conformance gap

| Tool | Scope | What it covers | What it leaves uncovered | Source |
|---|---|---|---|---|
| Backstage Software Templates | creating new components | Skeleton + inputs + publish to GitHub/GitLab; re-run with same parameters | The page I read does not describe updating an already-scaffolded project (**silence, not proof**) | [BS1] |
| Backstage catalog + Tech Insights | catalog entities | Tech Insights (community-plugins workspace): "facts" and "checks" over catalog entities, with a maturity package for rankings | Needs a Backstage deployment and a catalog; checks are written as plugin code or JSON rules; repo-shape rules are not provided out of the box (I read only the workspace README) | [BS2][BS3] |
| OpenSSF Scorecard | one repository | 19 default checks (branch protection, code review, pinned deps, SAST, token permissions, signed releases, ...) scored 0 to 10, risk-weighted | One repo at a time; no org scanning feature in the README; no built-in pass/fail gating; says scores can mislead; experimental `--catalog` for OSPS Baseline | [OS1] |
| repolinter (TODO Group) | one repository | Files (license, README, ...), file-content hash rules, axioms such as package manager, optional auto-fix | **Archived by its owner on 2026-02-06**, read-only | [RL1] |
| safe-settings | org-wide GitHub settings | Repo settings, branch protection, rulesets, teams, labels, environments; org / suborg / repo hierarchy with most-specific-wins; PR dry-run; webhook-driven drift correction; JS validators | GitHub settings only. Says nothing about repo contents, layout or dependency rules. Maintenance policy not stated on the page | [SS1] |
| GitHub org rulesets | org-wide GitHub rules | Rule insights dashboard, import/export JSON, REST and GraphQL management (the page read does not list the rule types or plan requirements) | Settings, not repo content | [GH1] |
| CODEOWNERS | per repo | Required code-owner review enforceable through branch protection or rulesets; invalid lines are silently skipped; unknown owners get no assignment | Only validates at read time on GitHub; no fleet-level "every project has an owner" check | [GH2] |
| Copier | template update | Regenerates old and new versions, re-applies local diff, 3-way merge with conflict markers or `.rej`; `copier check-update` with exit codes; relies on `.copier-answers.yml` | No conformance rules; Python-centric tooling; conflicts are manual | [CP1] |
| cruft | Cookiecutter template drift | `cruft check` exits 1 when behind the template, `cruft update` with review, skip lists, a GitHub Actions workflow that opens PRs | Python/Cookiecutter-based; README says updates need review; no policy layer | [CR1] |
| Renovate presets | dependency update policy | Org-wide shared presets by `extends` | Only what Renovate configures | [RN1] |
| moon | one workspace | `constraints` on layers/stacks/tags, CODEOWNERS generation, generator templates from git or npm | Single workspace only; no fleet | [M6] |
| Turborepo | one workspace | `boundaries` rules by tag | Single workspace only | [T10] |
| Nx | one workspace (and Nx Cloud) | `sync:check` in CI, task-level sync generators, boundaries (lint) | Fleet view across repos not documented in what I read | [N6] |

**What is genuinely missing, with evidence:**
1. *A repo-content conformance contract, polyglot, that is not tied to one build tool.* The nearest tool (repolinter) is archived [RL1]; Scorecard is security-posture only and per-repo [OS1]; moon, Turborepo and Nx check only their own workspace and only in their own vocabulary [M6][T10][N6].
2. *Template update plus conformance in one loop.* Copier and cruft update; they do not check policy [CP1][CR1]. Backstage creates; the page read does not describe updates [BS1].
3. *A fleet view of "how far is each repo from the standard".* safe-settings gives a fleet of GitHub settings [SS1]; Scorecard gives data per repo [OS1]; Backstage Tech Insights can compute it but only inside a Backstage deployment and by writing checks as plugin configuration [BS3].
4. *Per-folder licences, documentation-per-project, pinned-toolchain and no-secrets rules as one declarative file.* I found no tool offering these together. This is an absence-of-evidence claim; GitHub code search and package registries were not exhaustively searched.

Caveat: the market may have commercial tools (internal developer portals) that do parts of this behind sign-in. I did not review them.

## 9. Build vs delegate for execution

Options as framed in the brief. Effort numbers are my estimates for one experienced Rust developer working alone, not sourced.

### A. Delegate to moon + proto via an adapter (status quo)
- **What it gives:** task graph, hashing, local and remote cache (REAPI v2), toolchains including a WASM plugin system, flakiness retries, constraints, codeowners and generator features [M1][M2][M3][M5][M6][PR1]. moon is MIT and Rust [M4]; proto is MIT [PR1].
- **Effort:** low (weeks) to emit moon config from `codebase.toml` and parse results.
- **Risks:** moon's input model is greedy by default [M2]; task semantics are moon's, so the adapter can only express what the contract expresses and moon supports; single-vendor risk (moonrepo); moon features overlap Codebase's conformance surface (constraints, codeowners, generators), so there are two sources of truth unless Codebase generates moon config and treats it as output.
- **Contract needs:** task name, command, inputs, outputs, env, deps (project and task), tags, toolchain per project, project kind and layer.
- **Reversibility:** high, if repos only contain `codebase.toml` and moon files are generated and git-ignored or marked generated.

### B. Delegate to Turborepo / Nx / Bazel via adapters
- **Turborepo:** `turbo.json` is JS-first; Cargo, Go and Python are experimental and behind future flags that "may change at any time" [T13][T14]. No sandbox, no remote execution. Release cadence is fast and affected/hash fixes are frequent [T7], which is good for bug fixes but means the semantics move. Remote cache is free via Vercel or self-hosted [T4].
- **Nx:** richest feature set (affected by task, DTE, self-healing, release) but the paid features live in Nx Cloud, and the self-hosted bucket plugins are deprecated for a design flaw [N5][N8][N10]. Pricing by credits and machine-minutes [N9].
- **Bazel:** the correct-by-construction option with sandboxing and REAPI [B3][RA1]; the cost is declaring everything in build files, which is not a small-team tool for TS+Rust+Python+Go.
- **Effort:** adapter per backend 2 to 6 weeks; the contract has to be a lowest-common-denominator or a superset with "unsupported" errors.
- **Reversibility:** high for generated config, but each adapter adds a maintenance surface and a test matrix.

### C. Own a minimal runner (task graph + content-addressed local cache, no sandbox) and speak REAPI for the remote cache
- **Scope:** read `codebase.toml`, compute task DAG, compute hash (command, declared inputs, strict env, toolchain identity, lockfile hash, dependency task hashes), restore/store outputs in a local CAS, then a REAPI ActionCache+CAS client; affected via `git diff` against declared inputs.
- **Effort (my estimate):** a usable local runner with a few real tasks: 6 to 10 weeks. REAPI cache client: 2 to 4 more weeks. Hardening to "I would trust it on a customer repo": months, and it never really ends (see Turborepo's continued hash/symlink/affected fixes [T7]).
- **Risks:** exactly the past concern: false hits, undeclared inputs, env leakage. Without sandbox, correctness depends on user declarations, like turbo and moon [T3][M2]. You inherit every bug class in section 3 with a smaller test corpus than Turborepo, moon or Nx have accumulated. Cross-platform path and symlink semantics (macOS, Linux, Windows) are the usual time sink.
- **Contract needs:** same as A plus explicit hashing rules (what is hashed, in which order, schema version) so that a cache key is stable and documented.
- **Reversibility:** medium. Cache keys and the local store are internal; users keep `codebase.toml`; but once users depend on `codebase run` behaviour, replacing it with an adapter changes semantics (cache hits, ordering, output logs).

### D. Full engine (sandbox, remote execution, scheduler)
- **Effort:** many person-years (Bazel, Buck2 and Pants are multi-year, multi-team projects; I give no precise figure).
- **Risks:** competes directly with free, mature tools, and with Bazel/Buck2 on their home ground; no differentiation for a repo-conformance product.
- **Reversibility:** low (heavy investment, own protocol surface).
- **Verdict:** do not.

### Recommendation

**A now, with the contract designed for C. Revisit C only under the conditions below. Never D.**

Why:
1. The market gap is conformance, update and fleet (section 8), not execution. Every execution feature I checked is free or open and already maintained by teams with more users [T4][M4][RA1].
2. The correctness burden of caching is real and ongoing even for Vercel (hash, symlink and affected fixes in the last three releases [T7]). A cache bug in Codebase would damage trust in the part of the product (certification) that is supposed to be trustworthy.
3. A adapter keeps the "repos speak Codebase" promise. Adding C later is additive if the contract already holds inputs, outputs, env, deps and tags.
4. If Codebase ever caches, use REAPI so the user is not tied to a Codebase server [RA1][M3].

**Conditions under which I would change my mind (move to C):**
- moon becomes unmaintained or changes licence (I did not read moon's release history; the README page showed no releases) [M4].
- Codebase's contract needs semantics moon cannot express (for example per-kind task inheritance that conflicts with moon's inheritance model [M8]).
- Customers want one binary with no moon/proto install and are willing to accept "no sandbox".
- Turborepo's native Rust/Go/Python support stabilises and becomes the better adapter target than moon; then adapter B(Turborepo) is cheaper than C.
- A reproducible-build or provenance requirement (SLSA Build L2 or L3 [SL1]) needs control over how tasks run; note that SLSA level 2 and 3 are properties of the build platform and signing, not of the task runner, so a runner alone would not deliver them.

## 10. Proposed scope and roadmap

| Tier | Contents | What the user can do | Overlaps | Main risk |
|---|---|---|---|---|
| 1. MVP: certify + scaffold | `codebase.toml` schema; `new`/`add` from base + language layers; `check` (required files per kind, dependency rules between kinds, per-folder licences, every project documented, pinned toolchains, no secrets) | Start a repo and prove it conforms; run `check` in CI | repolinter (archived) [RL1], Copier [CP1], moon constraints [M6], Scorecard (partly) [OS1] | Rules too opinionated or too weak; secret detection quality (do not build a scanner; call an existing one, **unverified which**) |
| 2. Evolve + fleet | `update` (3-way, conflict markers, answers file, `check-update` exit codes); `status` across an org; machine-readable report | See how far every repo is from the base; pull base changes | Copier, cruft, safe-settings, Backstage Tech Insights [CP1][CR1][SS1][BS3] | Merge conflicts in generated files; fleet data needs a place to live (a GitHub App or a CI-published JSON) |
| 3. Execution adapter | `codebase run <task>` emits moon/proto config from the contract and delegates | One command surface for tasks, caching via moon | moon, proto, Turborepo, Nx | Two sources of truth if users edit generated config; adapter drift |
| 4. Own runner + local cache | Minimal DAG, strict env, hashed toolchain, local CAS | Run without moon | Turborepo, moon, Nx | Cache correctness (section 3) |
| 5. Remote cache | REAPI ActionCache+CAS client, write only from trusted refs | Share cache team-wide with bazel-remote or BuildBuddy | bazel-remote, BuildBuddy, Nx Cloud, Vercel [RA1] | CREEP-style poisoning [N8]; archive extraction safety (CVE-2026-71476) |
| 6. CI integration / bot | GitHub App or Action posting `check` and `status` results; PR that applies `update` | Zero-touch updates across the fleet | Renovate, cruft's workflow, safe-settings [RN1][CR1] | Permissions and token handling; cost of running the service |
| 7. Policy / gates | Required status and merge gates driven by `check`; ruleset sync | Block merges that break org policy | GitHub rulesets, safe-settings, CODEOWNERS enforcement [GH1][SS1][GH2] | Duplicating GitHub's own enforcement; vendor lock to GitHub |

### Features worth stealing
- **Turborepo:** `--dry=json` listing each task's hash, inputs, outputs, env [T2]; `--summarize` run records explaining misses [T2]; strict env mode default [T6]; `tag:` selectors and `boundaries` [T10]; telemetry transparency (`TURBO_TELEMETRY_DEBUG`) [T9]; HMAC signing option [T4].
- **Nx:** `sync:check` as a first CI step that fails fast when generated files drift [N6]; version plans for release intent [N7]; branch-scoped cache writes (CREEP mitigation) [N8].
- **moon:** `inheritedBy` conditions by language, layer, stack, tag, toolchain, with explicit merge strategies [M8]; `constraints` for layers and tag relationships [M6]; codeowners generation [M6]; `hasher.warnOnMissingInputs` [M6]; REAPI remote cache [M3]; templates from git or npm sources [M6].
- **proto:** `.prototools` plus WASM plugins, so toolchain support is data, not core code [PR1].
- **Bazel:** the hermeticity vocabulary [B1]; per-OS sandbox with graceful fallback [B3]; `--experimental_guard_against_concurrent_changes` idea [B2]; flaky retries with FLAKY status [B6].
- **Copier:** `check-update` with JSON and exit codes; `recopy`; answers file; migrations [CP1].
- **cruft:** `check` exit 1 in CI; skip lists [CR1].
- **Rush:** write-only-from-CI model via `RUSH_BUILD_CACHE_WRITE_ALLOWED` and read-only default for developers; audit plugin for inputs not in the key [R1].
- **safe-settings:** hierarchy org > suborg > repo, most specific wins; dry-run on PR [SS1].
- **Renovate:** org-level preset repo discovered by convention [RN1].
- **Scorecard:** per-check risk level and structured results for custom gating [OS1].
- **release-please:** manifest mode for monorepos [RP1].
- **Dagger:** typed artifacts and modules reading native config instead of a new DSL [DG1] (an idea for Codebase: read native files rather than duplicate them).

## 11. Licensing and business-model notes (positioning only)

- **Turborepo / Vercel:** Remote Caching is free; the managed cache is free on all plans including projects not hosted on Vercel; any HTTP server implementing the API spec can serve as a cache; OSS community implementations exist [T4]. Vercel monetises hosting, so the cache is a funnel. Turborepo's licence: **unverified** in this session.
- **Nx:** Nx Cloud has Hobby (free, 50K credits), Team (from $29/month), a CI plan in beta billed per worker minute, and Enterprise; Self-Healing CI consumes AI credits [N9][N10]. Nx's own licence was not stated on the page I read (**unverified**; I did not open the repo). Self-hosted caching via the official bucket packages needed a paid activation key and is now deprecated (secondary).
- **moonrepo:** moon and proto are MIT, written in Rust [M4][PR1]. moon's hosted cache story points to third-party Depot (`cache.depot.dev`) for the cloud option, self-hosting via any REAPI v2 server [M3]. Whether moonrepo has its own paid service now: **unverified** (pricing page returned 404).
- **BuildBuddy:** Personal tier free (100 GB of cache transfer, up to 80 remote-build cores), Team pay-as-you-go beyond 100 GB, Enterprise on request; open-source edition under MIT, on-prem enterprise is a paid offer [BB1].
- **Earthly:** no longer actively maintained; Earthly Cloud and Satellites shut down on 2025-07-16; company moved to a product called Earthly Lunar; community fork EarthBuild [E1]. Signal: build-tool vendors that sold hosted compute struggled; do not plan on hosted cache revenue.
- **Positioning takeaway:** the free-cache norm (Vercel, moon, bazel-remote) means Codebase cannot charge for caching. Value is in the contract, the update loop and the fleet view.

## 12. Sources (primary unless stated)

Turborepo
- [T1] Configuration reference, task model: https://turborepo.dev/docs/reference/configuration
- [T2] `turbo run` reference (`--affected`, `--filter`, `--dry`, `--summarize`): https://turborepo.dev/docs/reference/run
- [T3] Caching guide: https://turborepo.dev/docs/crafting-your-repository/caching
- [T4] Remote caching: https://turborepo.dev/docs/core-concepts/remote-caching (domain moved from turborepo.com, observed 301)
- [T5] Remote Cache API (OpenAPI): https://turborepo.dev/docs/openapi
- [T6] `--env-mode` strict/loose: within [T2] and [T1]
- [T7] Releases (v2.11.11 to v2.11.14 canary, Nov 2026): https://github.com/vercel/turborepo/releases
- [T8] `turbo watch`: https://turborepo.dev/docs/reference/watch
- [T9] Telemetry: https://turborepo.dev/docs/telemetry
- [T10] boundaries and tags: within [T1]
- [T11] Community server: https://github.com/ducktors/turborepo-remote-cache
- [T12] Hash inputs and pitfalls: within [T3]
- [T13] Experimental Cargo workspaces: https://turborepo.dev/docs/guides/tools/rust ; RFC: https://github.com/vercel/turborepo/discussions/13415
- [T14] Multi-language guide: https://turborepo.dev/docs/guides/multi-language
- `turbo prune`: https://turborepo.dev/docs/reference/prune (the page does not say whether non-JS projects are supported)

Nx
- [N1] Project graph: https://nx.dev/docs/features/explore-graph
- [N2] Affected: https://nx.dev/docs/features/ci-features/affected
- [N3] Cache task results: https://nx.dev/docs/features/cache-task-results
- [N4] Self-hosted caching (secondary, search-result summary): https://nx.dev/docs/guides/tasks--caching/self-hosted-caching
- [N5] Distributed task execution: https://nx.dev/docs/features/ci-features/distribute-task-execution
- [N6] Sync generators: https://nx.dev/docs/concepts/sync-generators
- [N7] `nx release`: https://nx.dev/docs/features/manage-releases
- [N8] CREEP advisory (CVE-2025-36852): https://nx.dev/blog/cve-2025-36852-critical-cache-poisoning-vulnerability-creep ; NVD: https://nvd.nist.gov/vuln/detail/CVE-2025-36852
- [N9] Pricing: https://nx.dev/pricing
- [N10] Self-Healing CI: https://nx.dev/docs/features/ci-features/self-healing-ci
- CVE-2026-71476 (secondary: search-result summary): https://nvd.nist.gov/vuln/detail/CVE-2026-71476

moon and proto
- [M1] Project concepts: https://moonrepo.dev/docs/concepts/project
- [M2] Cache and hashing: https://moonrepo.dev/docs/concepts/cache
- [M3] Remote cache guide (REAPI v2): https://moonrepo.dev/docs/guides/remote-cache
- [M4] Repository README: https://github.com/moonrepo/moon
- [M5] proto: https://github.com/moonrepo/proto (also [PR1])
- [M6] Workspace config (constraints, codeowners, hasher, telemetry, remote, generator): https://moonrepo.dev/docs/config/workspace
- [M7] Project dependencies: https://moonrepo.dev/docs/concepts/project
- [M8] Task inheritance: https://moonrepo.dev/docs/concepts/task-inheritance

Bazel and REAPI
- [B1] Hermeticity: https://bazel.build/basics/hermeticity
- [B2] Remote caching: https://bazel.build/remote/caching
- [B3] Sandboxing: https://bazel.build/docs/sandboxing
- [B4] (same as B3, darwin-sandbox)
- [B5] Bzlmod: https://bazel.build/external/overview
- [B6] Command-line reference (`--flaky_test_attempts`): https://bazel.build/docs/user-manual
- [RA1] REAPI repo and implementations list: https://github.com/bazelbuild/remote-apis
- [BR1] bazel-remote: https://github.com/buchgr/bazel-remote
- Buildbarn: https://github.com/buildbarn/bb-remote-execution
- [BB1] BuildBuddy pricing: https://www.buildbuddy.io/pricing

Other build tools
- [BK1] Buck2: https://buck2.build/docs/about/why/
- [P1] Pants: https://pantsbuild.org/stable/docs/introduction/welcome-to-pants
- [PL1] Please: https://please.build/
- [R1] Rush build cache: https://rushjs.io/pages/maintainer/build_cache/
- [MI1] mise tasks: https://mise.jdx.dev/tasks/
- [D1] devenv: https://devenv.sh/
- [NX1] Nix `sandbox` setting: https://nix.dev/manual/nix/stable/command-ref/conf-file.html
- [DG1] Dagger docs: https://docs.dagger.io/
- [E1] Earthly repo (status): https://github.com/earthly/earthly
- [LL1] Landlock: https://docs.kernel.org/userspace-api/landlock.html

Fleet, templates, policy
- [BS1] Backstage Software Templates: https://backstage.io/docs/features/software-templates/
- [BS2] Backstage catalog: https://backstage.io/docs/features/software-catalog/
- [BS3] Tech Insights: https://github.com/backstage/community-plugins/tree/main/workspaces/tech-insights
- [OS1] OpenSSF Scorecard: https://github.com/ossf/scorecard
- [RL1] repolinter (archived 2026-02-06): https://github.com/todogroup/repolinter
- [SS1] safe-settings: https://github.com/github/safe-settings
- [GH1] Org rulesets: https://docs.github.com/en/organizations/managing-organization-settings/managing-rulesets-for-repositories-in-your-organization
- [GH2] CODEOWNERS: https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners
- [CP1] Copier updating: https://copier.readthedocs.io/en/stable/updating/
- [CR1] cruft: https://github.com/cruft/cruft
- [RN1] Renovate presets: https://docs.renovatebot.com/config-presets/
- [RP1] release-please: https://github.com/googleapis/release-please
- [CS1] changesets: https://github.com/changesets/changesets
- [SL1] SLSA levels: https://slsa.dev/spec/v1.1/levels
- CycloneDX (SBOM format; v1.7 released 2025-10-21, standardised as ECMA-424 on 2025-12-10): https://cyclonedx.org/specification/overview/

## 13. Recent changes worth flagging (as of 2026-11-22)

- Turborepo moved its docs domain to `turborepo.dev`; added experimental native Cargo workspaces (RFC posted 2026-07-20, flag needs v2.10.6-canary.4 or later), experimental Go and Python integrations, managed tools in a content-addressed store and `turbo setup` / `turbo.lock`, and an experimental `turbo trace` (release notes of v2.11.11 to v2.11.13) [T7][T13]. I only read release-note summaries for the managed-tools features: details **unverified**.
- Nx: Nx Cloud now also sells a CI plan (beta) and Self-Healing CI; the docs describe task-based affected as default and project-based as legacy; the bucket-based cache plugins were deprecated on 2026-05-21 (secondary) [N2][N9][N10].
- Repolinter archived on 2026-02-06 [RL1].
- Earthly no longer maintained; Earthly Cloud shut down 2025-07-16; fork EarthBuild [E1].
- moon docs now list `constraints.enforceLayerRelationships` and `tagRelationships`, and `inheritedBy` conditions [M6][M8].
- Bazel 9 treats WORKSPACE as the pre-9.0 mechanism and Bzlmod as the way to declare externals (page does not say WORKSPACE was removed) [B5].

## 14. What I could not verify

- Affected detection in moon; Bazel "affected" equivalent; Buck2/Pants/Please/Rush/Lage affected and flaky features (cells marked "?").
- Turborepo's licence; Nx's licence; moonrepo's commercial offering and moon's latest release (README page showed an empty releases section).
- Nx flaky-task detection details (dedicated page 404); Nx Cloud organisation-level fleet features; Develocity features.
- Whether moon infers dependencies from `Cargo.toml` and `package.json`; whether `turbo prune` works for non-JS.
- Apple `sandbox-exec` deprecation (stated from background knowledge; no Apple primary page confirmed); bubblewrap behaviour on current distributions.
- The Nx custom remote cache OpenAPI document itself and the CVE-2025-36852 deprecation date: from search-result summaries of Nx and advisory pages, not from the pages opened directly (secondary).
- CVE-2026-71476 details: from search-result summaries of NVD and GitLab advisory DB (secondary).
- Whether Backstage Software Templates support updating an existing project (page silent).
- Whether a REAPI client could share a CAS with moon in practice (design inference, untested).
- Dependabot capabilities; GitHub org ruleset plan requirements; Mise task cache model; Lage; sapling/jj (skipped as not relevant).
- Existence of another tool called "Codebase" in this space: one web search found none; not exhaustive.
- All effort estimates (weeks, months): my reasoning, not sourced.

## 15. Open questions for the owner

1. Is Codebase for Bloomery's own repositories only, or a public tool? This decides licence, hosting of the fleet view and how much opinionated policy is acceptable.
2. Must `codebase.toml` be backend-neutral (adapters for moon, Turborepo, Nx) or is moon the long-term single backend? The first is much more work in tier 3.
3. How strongly should `check` own concerns that moon and Turborepo already have (constraints, boundaries, codeowners)? One source of truth means generating their config from Codebase.
4. Where does fleet data live: a GitHub App, a scheduled Action committing JSON, or Forgeron itself (an internal-tools platform could host the fleet dashboard)?
5. GitHub only, or also GitLab and others? It affects rulesets, CODEOWNERS and bot design.
6. Is "no sandbox" acceptable for a future runner if the docs say so plainly, or is a hermetic-or-nothing stance the product position?
7. What is the secret-scanning story: wrap an existing scanner, or only check that one is configured? (I did not research scanners.)
8. Name: confirm no conflict with an existing "Hallmark" tool or trademark before committing.
