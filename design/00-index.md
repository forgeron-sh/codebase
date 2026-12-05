# Codebase: design study (index)

Written 2026-11-22. The body of every file is in English; only this summary is in French. Decisions are files in `work/decisions/` ([14](14-decisions-log.md) is the table; the v0 ones were accepted on 2026-11-23); technology choices are spikes run by the missions that need them ([11](11-architecture-and-codebase.md) §12). The process is in `work/README.md`.

## Résumé (français)

- **Le produit, c'est le contrat, pas le moteur.** Le vide du marché est la conformité d'un dépôt, sa mise à jour et la vue de flotte, en plusieurs langages. L'exécution (tâches, cache) est un marché encombré et gratuit (Turborepo, Nx, moon sous MIT).
- **Ordre recommandé** : `check` + `new`/`add` (INI-0001), puis `update` avec reprise des conflits par un agent (INI-0002), puis la flotte : `status --org` et le bot de mise à jour (INI-0009), puis toolchains + runner sans cache, puis cache local derrière une barrière de correction, puis cache distant REAPI et CI, enfin le service.
- **Pas d'interface d'adaptateur moon** : un seul moteur, avec `import moon` pour migrer. Forgeron n'utilise moon que pour `typecheck`. Le besoin réel des propriétaires est la mémoire et le partage entre worktrees d'agents, pas un cache façon Turborepo.
- **Lire les manifestes natifs** (Cargo.toml, package.json, pyproject, go.mod), ne déclarer que ce qu'ils ne disent pas : kinds, règles, licences par dossier, arêtes entre écosystèmes.
- **Un seul format de tâches dans le groupe** : le vocabulaire de `checks.toml` (Assay), déjà utilisé par Fonderie. Deux moteurs de tâches dans le portefeuille sans format commun seraient une erreur : il faut un format et une spécification de clé communs.
- **Règles** : déclaratif TOML, puis expressions CEL, Starlark seulement sur preuve du besoin. Les règles d'import fines (dependency-cruiser, cargo-deny) sont déléguées et certifiées par leurs auto-tests, pas réécrites.
- **Toolchains** : posséder Node, Bun et les binaires simples ; déléguer Rust à rustup, Go à `GOTOOLCHAIN`, Python à uv. Lockfile par plateforme avec sha256 et provenance.
- **Cache** : SHA-256 (compatibilité bazel-remote), écritures distantes réservées aux refs de confiance vérifiées par le serveur via OIDC, aucun cache pour les builds de release. Cache désactivé par défaut tant que le corpus différentiel n'est pas propre 8 semaines.
- **Télémétrie en opt-in** : les lignes directrices 2/2023 de l'EDPB couvrent un logiciel qui « appelle la maison », même sans donnée personnelle.
- **Le nom est décidé : Codebase** (DEC-0001, 2026-11-23). C'est un mot générique : disponibilité (npm, crates.io, PyPI), domaine, marque et visibilité de recherche sont à vérifier avant la première sortie publique. L'analyse faite pour l'ancien nom Hallmark est conservée dans `13` §N comme méthode.
- **Risque principal** : un développeur pour plusieurs produits. Jig (bientôt renommé « mini factory ») et Bench ne sont plus des dépendances : le processus est interne (`work/README.md`). Il faut séquencer le portefeuille avant d'engager le moteur.
- **Premier vrai client de flotte** : les dépôts clients de Forgeron (un dépôt par client), où la plateforme ouvre déjà des PR.

## Map of the files

| File | Content |
| --- | --- |
| [01-vision-scope.md](01-vision-scope.md) | positioning, users and jobs, non-goals, product vs internal tool, open-core line, naming consequences, success criteria |
| [02-contract-codebase-toml.md](02-contract-codebase-toml.md) | full schema, Forgeron and Fonderie examples, inheritance, schema versioning, JSON Schema/LSP, native-file disagreements |
| [03-workspace-model-and-lint.md](03-workspace-model-and-lint.md) | the model, per-ecosystem inference, rule levels, CEL/Starlark/Rego/WASM comparison, waivers, autofix, self-tests, performance |
| [04-scaffold-and-update.md](04-scaffold-and-update.md) | MiniJinja, layers, composition, three-way update algorithm, conflicts, ownership, migrations, distribution, adoption |
| [05-toolchains.md](05-toolchains.md) | own vs delegate per toolchain, manifests as data, lock, verification, activation, Windows shims, offline/mirrors, bootstrap |
| [06-engine.md](06-engine.md) | task model, scheduler, hashing spec, store, restore, globs, affected, resources and locks, failure modes C1–C16 and the test strategy |
| [07-sandbox-and-trust.md](07-sandbox-and-trust.md) | per-OS enforceability, Landlock sandbox, observe mode, cache trust, poisoning, extraction safety, secrets, threat model |
| [08-remote-cache-and-ci.md](08-remote-cache-and-ci.md) | REAPI subset, cache server, R2 cost, GitHub Actions, sharding, flaky tests, telemetry and GDPR |
| [09-service-and-fleet.md](09-service-and-fleet.md) | fleet data model and location, status, update bot, GitHub Apps, gates, pricing hypotheses, multi-tenancy |
| [10-developer-experience.md](10-developer-experience.md) | first ten minutes, command surface, errors, explain, MCP, migrations, docs, accessibility, doctor, transcripts |
| [11-architecture-and-codebase.md](11-architecture-and-codebase.md) | crates and boundaries, plugin ABI, runtime, lints, tests, release, compatibility, dogfooding, technology checks, acceptance checks |
| [12-roadmap.md](12-roadmap.md) | initiatives and missions, entry/exit criteria, estimates, OSS timeline, dogfooding, kill criteria, staffing |
| [13-forgotten-and-wrong.md](13-forgotten-and-wrong.md) | what the plan forgets or gets wrong, corrections to the research |
| [14-decisions-log.md](14-decisions-log.md) | DEC-0005 to DEC-0045 as a table, positions on DEC-0001 to DEC-0004 |
| [15-open-questions.md](15-open-questions.md) | 20 questions for the owners, ordered by how much they block, with defaults |
| [16-repository-infrastructure-map.md](16-repository-infrastructure-map.md) | the repository-infrastructure candidates (hooks, secrets, hygiene, dependency health, release, forge policy...), ranked by value and effort, with the recommended order |
| [17-git-hooks-and-secrets.md](17-git-hooks-and-secrets.md) | git hooks as workflows, install and coexistence, staged scope, speed budget, trust and bypass, secret scanning behind a swappable tool (INI-0013) |
| [18-dependency-health.md](18-dependency-health.md) | licence policy, vulnerability audit and SBOM from the model (INI-0014) |
| [19-capabilities-and-engines.md](19-capabilities-and-engines.md) | capabilities required by the contract, interchangeable engines, config rendered not committed, one diagnostic type, editors and agents, the benchmarks that choose the fast engines (INI-0015, INI-0016) |
| [sources.md](sources.md) | numbered sources, contradictions with the research, unverified claims |

## The ten decisions that matter most

| # | Decision | Recommendation | Where |
| --- | --- | --- | --- |
| 1 | What the product is, and the order of tiers | contract + check + scaffold first; update and fleet second; execution later and gated | 01, 12; DEC-0002 |
| 2 | Engine architecture | one engine, no adapter trait; `import moon` / optional `export moon` | 06 §1; DEC-0006 |
| 3 | Contract vs native files | read manifests, declare only kinds, rules, licences, cross-ecosystem edges, tasks, toolchains | 02 §1; DEC-0007 |
| 4 | Task format across the group | Assay's `checks.toml` vocabulary; one shared key spec with Fonderie | 02 §3.8; DEC-0008, DEC-0043 |
| 5 | Rule languages | L1 TOML + CEL now; Starlark on evidence; WASM only for ecosystem plugins | 03 §4; DEC-0009–0011 |
| 6 | Code-level import rules | delegate to dependency-cruiser/cargo-deny and certify their self-tests; no tree-sitter in v1 | 03 §5; DEC-0012 |
| 7 | Update | Copier-style regenerate + three-way merge with per-file ownership and recorded hashes; data-only migrations | 04 §5; DEC-0014 |
| 8 | Toolchains | own Node/Bun/binaries, delegate Rust/Go/Python to their managers; per-platform lock with provenance | 05; DEC-0018, DEC-0019 |
| 9 | Cache correctness and trust | SHA-256 keys, machine-wide store shared by worktrees, cache default-off until 8 clean weeks, trusted-ref writes enforced by the server | 06, 07, 08; DEC-0022–0027 |
| 10 | Name, licence, telemetry | name decided (Codebase); clearance checks before public release; Apache-2.0 core, AGPL or closed service; telemetry opt-in | 01, 13 §N; DEC-0005, DEC-0028, DEC-0030 |

## Top risks

1. **Portfolio overload**: one developer, several products (13 B1, 15 Q1). Jig and Bench are no longer prerequisites.
2. **Cache correctness** as a permanent cost: budget a third of engine time for the corpus; gate the cache (06 §15).
3. **Three task engines** in the group without a shared format and key spec (13 I1).
4. **Name and trademark** collision in the same audience (13 §N).
5. **Conformance as bureaucracy and update fatigue**: adoption by waivers, warnings before errors, batched PRs (13 B4, B5).
6. **Supply chain**: Codebase downloading every toolchain becomes the highest-value target (05 §5, 07 §8, 13 T1).
7. **Incumbents** (Turborepo, Nx, moon, GitHub) adding conformance or template sync (13 B2, B3).
