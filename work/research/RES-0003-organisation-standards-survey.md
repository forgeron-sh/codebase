+++
id = "RES-0003"
title = "How organisations share a way of building repositories, and keep it updated"
status = "current"
kind = "survey"
checked = "2026-12-07"
feeds = ["DEC-0087"]
+++

## Question

How do copier, cruft, projen, Nx, Renovate presets, Maven parents and BOMs, Gradle convention plugins, devcontainer Templates and Features, and org policy tools compose a standard and propagate its updates?

## Findings


Research for the repository manager's "layer" concept. All pages were retrieved on 2026-12-07. Most documentation pages carry no publication date; where a page shows a version or date, it is given. Quotes are verbatim from the page named. **[unverified]** marks a claim not confirmed on a primary page during this research (from memory or from a secondary source); do not build on it without checking.

### 1. Per-system findings

#### 1.1 Copier
- **Vocabulary**: template, answers file (`.copier-answers.yml`), questions, tasks, migrations.
- **Composition**: no template inheritance. One template can reuse Jinja macros and YAML (`!include`). To combine several templates in one project, each template gets its own answers file: "Copier has you covered. You just need to use a different answers file for each one." (examples: `.copier-answers.main.yml`, `.copier-answers.pre-commit.yml`, `.copier-answers.ci.yml`). The docs state that "All 3 templates are completely independent". So composition happens in the project, and nothing orders the templates or settles conflicts between them.
- **Updates**: `copier update` regenerates a clean project from the old template version and the recorded answers, computes the diff from that to the current project (the user's own changes), renders the new version, then reapplies the user's diff. In effect this is a three-way merge (base = old render, theirs = new render, ours = repo). The template and the project must both be git repositories, and the template needs tags. "Copier will do its best to respect your project evolution by using the answers you provided when copied last time." Conflicts: "`--conflict inline` (default): Updates the file with conflict markers", or `--conflict rej` for `.rej` files. Version-gated `_migrations` run "when *new version >= declared version > old version*".
- **Partly owned files**: `_skip_if_exists` ("files/folders that must be skipped only if they already exist, but always be present"), `_exclude`. Otherwise every file goes through the merge.
- Source: https://copier.readthedocs.io/en/stable/updating/ ; https://copier.readthedocs.io/en/stable/configuring/

#### 1.2 cookiecutter + cruft
- **Vocabulary**: template ("cookiecutter"), `.cruft.json` (template git hash and variables).
- **Composition**: none (one template per project).
- **Updates**: `cruft check` fails CI on drift ("If the project is out-of-date an error and exit code 1 will be returned."). `cruft update` diffs the old and new template renders and applies the patch after review ("If there are any updates, cruft will have you review them before applying."). Conflict handling with `.rej` files: **[unverified]**, not on the README.
- **Partly owned files**: `skip` list in `.cruft.json` / `[tool.cruft]`.
- Source: https://cruft.github.io/cruft/

#### 1.3 projen
- **Vocabulary**: project type, component, synthesis (`synth`), `.projenrc`, escape hatch.
- **Composition**: code. Project types are classes (you subclass them to make your own), and components are added to a project. "Projects are the top level component in projen and the entry point for all other components." Order and conflicts follow ordinary code semantics.
- **Updates**: regeneration. The projenrc program re-synthesizes every managed file: "re-running `pnpm dlx projen` to synthesize again". An organisation ships its project type as a package, and an update is a version bump of that package followed by re-synthesis.
- **Partly owned files**: none, by design. Generated files are wholly owned: "most files are marked read-only", and "Anti-tamper: CI builds will fail if a synthesized file is modified manually." Repo-specific changes go through the definition, or through escape hatches on file components: "`addOverride`, `addDeletionOverride`, `addToArray` and `patch`", with JSON Patch for object files.
- Source: https://github.com/projen/projen/blob/main/README.md ; https://projen.io/docs/concepts/projects/ ; https://projen.io/docs/concepts/escape-hatches/

#### 1.4 Nx: generators, presets, migrations
- **Vocabulary**: plugin, generator, preset (a generator that `create-nx-workspace --preset` runs), executor, migration.
- **Composition**: generators can call other generators. Changes accumulate in an in-memory `Tree` and are written only at the end, which is what makes `--dry-run` work (from the docs and secondary mirrors; exact API **[partly unverified]**, see https://nx.dev/docs/kb/composing-generators).
- **Updates**: `nx migrate` is the strongest precedent for codemod-based updates. It "applies the package version updates to your `package.json` and writes a `migrations.json` file", and `--run-migrations` applies them in order. Each plugin "can provide migrations for its area of competency." The current docs also list prompt-based (AI) and hybrid migrations next to generator-only ones ("Generator-only migrations run automatically.").
- **Partly owned files**: migrations edit files in place (AST or JSON edits), so the file can be shared between the plugin and the repo.
- Source: https://nx.dev/docs/features/automate-updating-dependencies

#### 1.5 moon templates
- **Vocabulary**: template (`template.yml`), variables, partials, frontmatter.
- **Composition**: `extends` (since v1.19.0): "One or many other templates that this template should extend." "Will deeply inherit all template files and variables." Template locations can be local paths, globs, archive URLs, `git://` or `npm://`.
- **Updates**: none documented. One-shot generation.
- **Partly owned files**: per-file frontmatter `force` ("will always overwrite a file of the same name"), `skip`, `to`. JSON/YAML merging into existing files: not documented on the pages read **[unverified]**.
- Source: https://moonrepo.dev/docs/config/template ; https://moonrepo.dev/docs/guides/codegen

#### 1.6 Backstage software templates
- **Vocabulary**: Software Template, parameters, steps, actions, scaffolder, task.
- **Composition**: steps that call actions (`fetch:template`, `publish:github` exist **[unverified on the page read]**). No template inheritance is documented.
- **Updates**: none. "Each execution of a template is treated as a unique task". "Start Over" reruns the template to create something new; it does not update an existing repository.
- Source: https://backstage.io/docs/features/software-templates/ (stable docs v1.57.0)

#### 1.7 Turborepo generators
- Plop-based `turbo gen`, plus `turbo gen workspace [--copy]` to copy a package. "Turborepo will automatically detect any generator configurations within your repo." No update mechanism documented.
- Source: https://turborepo.dev/docs/guides/generating-code (updated 2026-12-04)

#### 1.8 Yeoman
- **Vocabulary**: generator, subgenerator, run loop priorities, `composeWith`.
- **Composition**: `composeWith`, ordered by priority group and then by call order: "Execution between the generators is the same order as `composeWith` was called."
- **Conflicts**: writes go to a shared in-memory file system, and "every write happening on a pre-existing file will go through a conflict resolution process", which "requires that the user validate every file write that overwrites content". Overwrites are interactive and done one file at a time.
- **Updates**: none beyond rerunning the generator over the project.
- Source: https://yeoman.io/authoring/composability ; https://yeoman.io/authoring/file-system

#### 1.9 Renovate shareable presets (the closest model to an org standard that stays live)
- **Vocabulary**: preset, `extends`, `ignorePresets`, mergeable option.
- **Composition**: "Presets can be nested." Ordered list: "If there is a logical conflict between presets, then the last preset in the "extends" array "wins"." Merge semantics depend on the option: "When an array or object configuration option is `mergeable`, it means that values inside it will be added to any existing object or array that existed with the same name". A non-mergeable option replaces the earlier value ("any config setting a list of PR labels will replace any existing list"). Within `packageRules`, "later rules may override configuration options from earlier ones". A consumer can drop parts of the chain with `ignorePresets`.
- **Hosting and versioning**: `github>org/repo[:name][//path][#tag]`, or `local>`. "You can set a Git tag (like a SemVer) to use a specific release of your shared config." Without a tag, the default branch is used, so changes apply immediately.
- **Org default**: during onboarding, Renovate looks for `default.json` in a `renovate-config` repository of the group or org, nearest first, and also for `renovate-config.json` in the `.github` repository.
- **Updates**: by reference. The repository holds only `extends`, and the preset is resolved on every run. No files are copied, so nothing has to be merged.
- Source: https://docs.renovatebot.com/config-presets/ (v45.17.1) ; https://docs.renovatebot.com/key-concepts/presets/ ; https://docs.renovatebot.com/configuration-options/

#### 1.10 ESLint and TypeScript shareable configs
- ESLint flat config: an array of config objects, plus an `extends` key inside `defineConfig` that takes a config object or a whole shareable config array. The page says "you'll use a combination of predefined and shareable configs along with your own overrides". The rule that later objects override earlier ones is not stated on the page read **[unverified there; it is ESLint's documented cascade elsewhere]**.
- TypeScript `extends`: "The configuration from the base file are loaded first, then overridden by those in the inheriting config file." `files`, `include` and `exclude` from the inheriting file *overwrite* the base ones, `references` is not inherited, and "circularity between configuration files is not allowed". Since TS 5.0, `extends` takes an array: "Writing this is kind of like extending `c` directly, where `c` extends `b`, and `b` extends `a`. If any fields "conflict", the latter entry wins." In other words, mixins are linearised into a chain.
- Updates: by package version (npm), resolved each time the tool runs.
- Source: https://eslint.org/docs/latest/use/configure/combine-configs ; https://www.typescriptlang.org/tsconfig/#extends ; https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-0.html

#### 1.11 Dev Container Templates and Features
- **Templates**: a folder with `devcontainer-template.json`, options substituted into the files, and `optionalPaths` the user may decline. "Each Template is individually versioned according to the semver specification." No update mechanism.
- **Features**: installable units that form a real dependency graph. "The optional `dependsOn` property indicates a set of required, “hard” dependencies", evaluated recursively; if a dependency cannot be installed, "the entire dev container creation should fail". "The `installsAfter` property indicates a “soft dependency” that influences the installation order", which applies only to Features already selected and is "**not** evaluated recursively". The order comes from round-based topological sorting with a stable tie-break. The user can set priorities with `overrideFeatureInstallOrder`, but that "cannot “pull forward” a Feature until all of its dependencies ... have been installed". A cycle is an error.
- Features are referenced by OCI ID and version (`ghcr.io/devcontainers/features/node:1`), so they too are live by reference.
- Source: https://containers.dev/implementors/features/ ; https://containers.dev/implementors/templates/

#### 1.12 Nix flake templates and devenv
- `nix flake init`: copies a template and "will not overwrite existing files". No update mechanism (the command is marked experimental, Nix 2.28 manual).
- devenv `imports`: local directories (v1.10+) or remote inputs (v2.4.1+), resolved recursively and combined into one environment. "The importing project's `devenv.lock` is the single lock file for the composed environment." When two inputs have the same name, the root's declaration wins. `devenv update <input>` moves one input. Merging relies on the Nix module system (not described on the page read).
- Source: https://nix.dev/manual/nix/2.28/command-ref/new-cli/nix3-flake-init ; https://devenv.sh/composing-using-imports/

#### 1.13 GitHub org `.github` repository
- Default community health files (CODE_OF_CONDUCT, CONTRIBUTING, SECURITY, SUPPORT, FUNDING, issue/PR templates, discussion forms…) apply to every repository that has none of its own. A repository file replaces the default; nothing is merged: "none of the contents of the default `.github/ISSUE_TEMPLATE` folder will be used." "You cannot create a default license file."
- Updates: live by fallback, because the files are never copied.
- Source: https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file

#### 1.14 repolinter (TODO Group)
- Rulesets (JSON/YAML) with `axioms`, `rules`, and optional `fix` actions (e.g. `file-create`). "A ruleset can extend another ruleset, in which case the two files will be recursively merged", "up to 20 rulesets deep" (the limit as stated by the README). **Archived**: "This repository was archived by the owner on Feb 6, 2026."
- Source: https://github.com/todogroup/repolinter

#### 1.15 OpenSSF Scorecard and Allstar
- Scorecard: heuristic checks (Security-Policy, License, Branch-Protection, Pinned-Dependencies, Dangerous-Workflow, Token-Permissions, …), each scored 0–10. It measures and does not enforce.
- Allstar: org policy in an `.allstar` repository (`allstar.yaml`, opt-out strategy recommended), with per-repository `.allstar/` overrides when the org allows repo override. Actions are `log`, `issue` ("Only one issue is created per policy"; closed automatically when fixed), and `fix` for some policies. "The OpenSSF-hosted Allstar GitHub App has been retired"; organisations must self-host.
- Source: https://github.com/ossf/scorecard ; https://github.com/ossf/allstar

#### 1.16 create-cloudflare (C3)
- Templates from a git repository, fetched with degit. A minimum is required (package.json, Wrangler config, `src/`). For frameworks, C3 "directly uses the framework's own command". No project update; `--auto-update` only updates C3 itself.
- Source: https://developers.cloudflare.com/pages/get-started/c3/

#### 1.17 Maven: archetypes, parent POM, BOM
- Archetype: "an original pattern or model from which all other things of the same kind are made". One-shot generation, but additive (e.g. the site archetype applied to an existing project).
- Parent POM: inheritance of the build standard, the strongest precedent. "All POMs extend the Super POM unless explicitly set". Merged elements: dependencies, developers, plugin lists, plugin executions with matching ids, plugin configuration, resources. Variables "are processed _after_ inheritance", so the child's definition wins. There is a single parent: "a project can only inherit from a single parent. To accommodate this, projects can import managed dependencies from other projects" (`<scope>import</scope>`, BOM). The result is single inheritance for the build, plus mixins for version catalogues.
- Updates: by version bump of the parent or BOM. Nothing is copied.
- Source: https://maven.apache.org/guides/introduction/introduction-to-the-pom.html ; https://maven.apache.org/guides/introduction/introduction-to-dependency-mechanism.html ; https://maven.apache.org/guides/introduction/introduction-to-archetypes.html

#### 1.18 Spring Initializr
- A generation API driven by metadata (dependency groups, BOMs, compatibility ranges) and extended with `ProjectContributor` / ordered `BuildCustomizer` beans. Updates apply to the *metadata* (`InitializrMetadataUpdateStrategy`), not to generated projects. Generated projects stay up to date through the Spring Boot parent or BOM (default parent not confirmed on the page read **[unverified]**).
- Source: https://docs.spring.io/initializr/docs/current/reference/html/ (v0.25.0)

#### 1.19 Gradle convention plugins
- "A convention plugin is a type of pre-compiled script plugin." "They can apply and configure plugins, create new tasks and extensions, set dependencies, and much more." They live in `buildSrc/` or an included `build-logic/` build, and a project opts in with `id("myproject.publishing-conventions")`. One convention plugin applying another: allowed by the plugin model, but not shown on the page **[inference]**. Shared across repositories by publishing the plugin.
- Source: https://docs.gradle.org/current/userguide/implementing_gradle_plugins_convention.html

#### 1.20 Bazel macros
- Symbolic macros (default in Bazel 8) wrap rules with typed attributes, `inherit_attrs`, enforced naming (`name_` prefix), visibility kept inside the macro by default, and finalizers that see the whole package. They encode conventions as code that is called, not copied. Organisational use is not described on the page **[inference]**.
- Source: https://bazel.build/extending/macros

### 2. Three ways a standard reaches a repository

| Mode | Systems | Update path | Who owns the file |
|---|---|---|---|
| **A. Copy once** | cookiecutter, Yeoman, Backstage, Turborepo, moon, C3, Nix flake init, archetypes, devcontainer Templates | none (rerun, by hand) | repository |
| **B. Copy and track** | copier, cruft | three-way merge from recorded answers and version, conflict markers | shared, merged |
| **B'. Copy and migrate** | Nx migrate | ordered codemods per plugin version | shared, edited in place |
| **C. Synthesize** | projen | full regeneration from a definition, read-only output, CI anti-tamper | the standard (repo uses overrides) |
| **D. Reference** | Renovate presets, ESLint/TS configs, Maven parent/BOM, Gradle plugins, devcontainer Features, devenv imports, `.github` defaults, Bazel macros | bump a version or tag, resolved at use time | the standard; the repo adds its own layer on top |
| **E. Check** | Scorecard, Allstar, repolinter | issues, optional fixes | the repository; the standard only judges |

### 3. Synthesis

**Composition model.** Three models occur:
1. *Single inheritance chain* (Maven parent, TS before 5.0). Simple, but it failed at scale: Maven had to add BOM import because "a project can only inherit from a single parent".
2. *Ordered mixin list, last wins* (Renovate `extends`, TS 5.0 `extends: [...]`, ESLint arrays, moon `extends`, Yeoman call order). TypeScript defines a list explicitly as a linearised chain. Renovate adds per-option merge semantics (mergeable arrays are appended, scalars are replaced) and `ignorePresets` to remove an inherited piece. This is the best understood model for configuration.
3. *Dependency graph with ordering* (devcontainer Features: hard `dependsOn`, soft `installsAfter`, stable topological sort, user priority that can never break the graph, cycles are errors). This is the best specified model when units *do* something (install tools, create files) and need each other.

Recommendation: declare units with hard and soft dependencies (model 3) and resolve them into one deterministic linear order. Inside that order, merge configuration with per-key semantics (model 2: mergeable lists are appended, scalars go to the last writer, explicit removal is allowed). Two units writing the same scalar or the same whole file with no declared order should be an error, not a silent last-wins (devcontainer's rule: fail on an unresolvable graph).

**Update propagation.** Reference (D) is the cheapest and most reliable way to update: nothing has to be merged, because the repository holds a pointer and a version. Use it wherever the tool reads a shared config (lint, TS, Renovate, CI reusable workflows, community files). For files that must exist physically in the repository, the evidence points to two workable options: projen-style *wholly owned, regenerated, read-only, checked in CI* files (C), and copier-style *three-way merge from recorded answers and version* (B) for files both sides edit. Nx shows that structural changes (moving folders, renaming config keys) need *versioned migrations* (B'). Copy once (A) is how standards drift. Pin versions (Renovate `#tag`, Maven version, copier tags, OCI tags) and record the applied version in the repository (copier answers file, `.cruft.json`, devenv lock).

**Partly owned files.** No system merges free text well. Options that work: split ownership by file (projen read-only versus the repo's own files; `.github` "repo file replaces default"); structured patching of object files (projen `addOverride`/JSON Patch, Renovate mergeable keys); a local file that extends the shared one (tsconfig/eslint/renovate `extends`); marked regions (not seen in these systems; **[no precedent found]**). Prefer giving each file one owner and letting the repository extend the shared file by reference.

**Names.** The widely understood terms: *template* (copy once), *preset* (Renovate, Nx: a named configuration bundle you extend), *config/extends* (lint, TS), *parent* (Maven), *convention plugin* (Gradle), *feature* (devcontainer: an installable unit with dependencies), *migration* (Nx, copier: a versioned change). "Layer" suggests a stack with override order, which matches model 2 but not a dependency graph; it has no precedent among these systems. Possible split: **preset** (or *profile*) for the organisation's named bundle, composed of **features** (units with `dependsOn`), shipped with **migrations**. Calling the whole thing the organisation's *standard* or *convention* would match Gradle's "convention" usage.

**Contents of an organisation's standard and of the repository.** In the standard: folder architecture and kinds of projects with their dependency rules (the role Bazel macros/visibility and dependency rules play); tool-to-duty mapping and pinned tool versions (BOM-like); shared config bases (lint, TS, CI, Renovate) published and referenced; community/security files (SECURITY, CONTRIBUTING, CODE_OF_CONDUCT) as fallbacks or wholly owned files; agent instructions as a shared base plus a repository section; checks that verify conformance (Scorecard/Allstar style, issue or fix). In the repository: its name and identity answers, its LICENSE (GitHub itself refuses a default licence), its own packages and apps, local overrides through `extends`, the recorded standard version and answers, and any explicit opt-outs (Allstar repo override, Renovate `ignorePresets`), which should be visible and checkable rather than silent edits.

## Sources

Each finding names its source inline, with its URL; all were read on 2026-12-07 from the official docs or the tool's own repository. Claims marked unverified could not be checked on a primary page.
