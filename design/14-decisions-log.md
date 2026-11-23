# 14. Decisions log

## How this log maps onto Jig

Codebase's repository follows Jig [I3][I5]. A decision is a Markdown file `.jig/decisions/DEC-nnnn-<slug>.md` with TOML front matter (`id`, `title`, `kind`, `supersedes`, `enforced_by`, `advisory`, `affects`, `recommendation`, and for `kind = "tech"`: `covers`, `evidence`), and its status (`proposed` → `accepted` | `rejected`, then `superseded`) is an event in `refs/jig/log`, never a field in the file [I3]. Ids are per repository, never reused; another repository cites them as `codebase:DEC-0012`, and Bench verdicts are cited as `bench:DEC-nnnn` [I4].

So this log uses **Jig's ids directly**, continuing Codebase's existing sequence: DEC-0001 to DEC-0004 already exist as proposed [I5]; the new ones start at DEC-0005. Every new entry is **proposed**: to be written into `.jig/decisions/` by the owner (this study writes only under `design/`), then accepted or rejected with `jig decide accept|reject` once the CLI exists, or by hand-seeded events until then, as the existing four were [I5]. Kinds follow Jig's list (`product | architecture | tech | process`) [I3]. A `tech` decision stays proposed until Bench's verdict exists or the owner records the "small utility, no spike" exemption Bench's DEC-0006 allows [I4].

Column "Rev." is reversibility: H high (cheap to undo), M medium, L low (expensive once users depend on it).

## Existing decisions, with this study's position

| Id | Title | Study's position |
| --- | --- | --- |
| DEC-0001 | Name Codebase, CLI `codebase` | Keep as codename; superseded by DEC-0005 if accepted. Fix `kind = "naming"` (DEC-0040) |
| DEC-0002 | Contract of a repository, not a build system | Accept; sharpened by DEC-0006, DEC-0024 |
| DEC-0003 | Execution embedded; moon/proto as migration adapter | Accept the direction, reject the adapter as runtime interface: partly superseded by DEC-0006 |
| DEC-0004 | One static Rust binary with strict lints | Accept; fix `kind = "stack"` (DEC-0040); licence settled by DEC-0030 |

## New decisions

| Id | Kind | Question | Options | Recommendation and rationale | Rev. | Revisit trigger | Affects / file |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DEC-0005 | process | Public name | a. keep Hallmark; b. rename before public release; c. rename later | **b**: npm/crates/PyPI taken, 59k-star agent skill, HALLMARK+ in classes 9/42 (secondary) [X1]–[X5]; codename until then; all strings from one constant | M | clearance result | DEC-0001; 13 §N |
| DEC-0006 | architecture | Engine behind an adapter interface? | a. trait with moon + native; b. one engine, `import`/`export moon` | **b**: one-use abstraction (Fonderie rule 9 [I2]); moon barely used in Forgeron [I1] | H | a paying moon user refusing to migrate | supersedes part of DEC-0003; 06 §1 |
| DEC-0007 | architecture | Duplicate or read native manifests? | a. declare everything; b. read manifests, declare only what they cannot state | **b**: avoids turbo's manual sync problem [T14]; model built from git index + manifests, no resolver | L | a manifest family proves unparseable | 02 §1, 03 §2 |
| DEC-0008 | architecture | Task definition format | a. new; b. moon's; c. Assay's `checks.toml` vocabulary, `checks.toml` read as tasks | **c**: already the format of Fonderie, Jig, Bench [I2]–[I4] | M | Fonderie changes the format | 02 §3.8, 16 |
| DEC-0009 | architecture | Rule levels | a. L1 only; b. L1+L2+L3 at once; c. L1+L2 now, L3 on evidence, delegate rules | **c** | H | 3 rules need L3; or no L2 rule after 3 months | 03 §3 |
| DEC-0010 | tech | L2 language | CEL, Starlark-only, regorus, none | **CEL** (`covers = ["cargo:cel"]`), evidence pending BN-01; hypothesis ring trial | H | BN-01 verdict | 03 §4 |
| DEC-0011 | tech | L3 language | Starlark, Rhai, WASM, JS | **Starlark** (`cargo:starlark`), later; BN-02; hypothesis assess | H | BN-02 | 03 §4 |
| DEC-0012 | architecture | Parse source for import graphs? | a. tree-sitter now; b. delegate and certify, revisit on demand | **b**: Forgeron's import rules are folder-level, need module resolution [I1] | H | 3 repos need "neutral entry" rules; a language without a tool | 03 §5 |
| DEC-0013 | tech | Template engine | MiniJinja, Tera 2, handlebars, own | **MiniJinja** (`cargo:minijinja`), deterministic + golden corpus; BN-03 | M | BN-03; maintainer risk | 04 §2 |
| DEC-0014 | architecture | Update algorithm | a. 2-way overwrite; b. Copier-style regenerate + 3-way, per-file ownership, recorded hashes | **b** [X57] | L | merge success < 80 % in fleet updates | 04 §5 |
| DEC-0015 | architecture | Layer distribution | git+tags, OCI, registry, packages | **git, pinned by commit + tree hash**; OCI later | M | enterprise mirroring need | 04 §6 |
| DEC-0016 | architecture | Inheritance | flat; org > repo > project with locked keys | **hierarchy with `locked`**, provenance via `explain` [M8][SS1] | M | | 02 §6 |
| DEC-0017 | process | Waivers | free-form; must expire, owner, locked rules unwaivable | **must expire (default max 90 days), owner required** | H | | 03 §7 |
| DEC-0018 | architecture | Toolchain ownership | own all; delegate all; own simple + delegate Rust/Go/Python | **own Node/Bun/Deno/binaries; rustup, GOTOOLCHAIN, uv delegated** [X20][X21][X18] | M | rustup stagnates; signed Rust downloads required [X22] | 05 §2 |
| DEC-0019 | architecture | Tool manifests and lock | own; aqua runtime; proto plugins | **own format close to proto v2 + aqua importer; lock per platform with sha256/provenance** [X7][X9][X11] | M | BN-09 shows maintenance burden | 05 §3, §5 |
| DEC-0020 | architecture | Activation | shims; PATH hook; exec | **exec/run first, shell hook, shims opt-in; native .exe launcher on Windows** [X28][X29] | H | IDE users complain | 05 §6 |
| DEC-0021 | architecture | Daemon | yes; no + stat cache | **no daemon** | H | warm no-op > 1 s at 2k projects | 06 §12 |
| DEC-0022 | architecture | Digest function | BLAKE3; SHA-256 | **SHA-256** for keys and CAS (bazel-remote keys by SHA-256 [X46]); key schema versioned | M | hashing > 10 % of no-op time; shared store with Lode | 06 §4 |
| DEC-0023 | architecture | Store and resource scope | per repo; machine-wide | **machine-wide CAS shared by worktrees + machine-wide resource broker** (replaces Forgeron's lock [I1]) | M | multi-user build hosts | 06 §5, §10 |
| DEC-0024 | process | When does the cache ship? | with the runner; behind a gate | **runner first; cache default-on only after 8 clean weeks of differential corpus** | H | corpus clean from start | 06 §15 |
| DEC-0025 | architecture | Sandbox and observe | none; full; Linux Landlock + observe (ptrace) + write-diff everywhere | **Linux Landlock opt-in; observe mode in scheduled CI; none on macOS/Windows** [X40][X41][X43] | H | seccomp-unotify ready; demand on macOS | 07 §2–3 |
| DEC-0026 | architecture | Remote cache | own protocol; turbo HTTP; REAPI subset | **REAPI v2 cache subset; recommend bazel-remote; own server later as OIDC-aware front** [X45][X46] | M | | 08 §2–3 |
| DEC-0027 | architecture | Who writes the shared cache | everyone; CI; trusted refs server-enforced | **trusted refs from OIDC claims, PR namespaces, release builds bypass cache** [N8][X56] | M | | 07 §4 |
| DEC-0028 | process | Telemetry | opt-out; opt-in; none | **opt-in**, documented payload, `DO_NOT_TRACK` honoured [X58] | H | legal advice says otherwise | 08 §8 |
| DEC-0029 | architecture | Fleet data location | CI artifacts; policy branch; App DB; Forgeron | **artifacts → policy branch (OSS); App DB (paid); owners' dashboard as a Forgeron tool** | M | first paying customer | 09 §3 |
| DEC-0030 | product | Licences | Apache everything; Apache CLI + AGPL service; closed service | **Apache-2.0 CLI, layers, cache server, Action; service AGPL-3.0 or closed (owner)**, following D-085's pattern [I1] | L | investor/customer constraints | 01 §5 |
| DEC-0031 | process | `CLAUDE.md` form | symlink; `@AGENTS.md` file | **file**, portable to Windows | H | | 13 I6 |
| DEC-0032 | process | Version pinning rule | exact everywhere; per ecosystem and kind | **per ecosystem/kind; lockfile committed everywhere**; amends Codebase's AGENTS.md rule | H | | 13 I2 |
| DEC-0033 | architecture | Secret scanning | build; delegate gitleaks; trufflehog | **delegate to gitleaks (MIT); not trufflehog (AGPL) in defaults** [X69] | H | gitleaks unmaintained | 07 §7 |
| DEC-0034 | architecture | Agent interface | none; CLI JSON; MCP server | **MCP server, read-mostly; writes via the agent's own edits** | H | | 10 §8 |
| DEC-0035 | process | Platform tiers | | **Tier 1 for check/new/update on macOS/Linux/Windows from day one; engine/tools Windows tier 2** | M | first Windows user of `run` | 11 §10 |
| DEC-0036 | product | Forges | GitHub; GitHub + GitLab | **GitHub only; Forge trait at the second forge** | H | a customer on GitLab | 09 §10 |
| DEC-0037 | architecture | Shared files with Jig | Codebase owns AGENTS.md; Jig owns it; regions | **marked regions; Jig's `brief` region is foreign to Codebase** [I3] | H | | 04 §4, 16 |
| DEC-0038 | architecture | Shared code with Jig/Bench | none; publish pure model crates + `workspace --json` | **publish `codebase-contract`/`codebase-model`; JSON as the stable interface** | M | Jig prefers its own manifest reader | 16 §4 |
| DEC-0039 | process | Error standard | | **code, what, why, fix, docs, location** | H | | 10 §4 |
| DEC-0040 | process | Fix kinds of DEC-0001/DEC-0004 | | **rewrite as `process`/`architecture` (or extend schema via Jig DEC-0024)** | H | | 13 I7 |
| DEC-0041 | product | Language layer order | all four; TS+Rust first | **TS + Rust; Python, Go on first external request** | H | external request | 13 I10 |
| DEC-0042 | process | Release engineering | | **attestations + minisign + SBOM + reproducible-rebuild job; dist pending BN-20** [X61][X62] | M | | 11 §9 |
| DEC-0043 | architecture | Ownership of task execution across the group | Codebase local, Assay sandboxed, Jig delegates; or one engine | **Codebase = local runner; Assay = sandboxed evidence; shared format + key spec doc** (owner + Fonderie decision) | L | Fonderie prefers to reuse Codebase's engine | 13 I1, 16 §3 |
| DEC-0044 | architecture | Agent handoff for conflicted updates | none; guide + state for an agent; Codebase calls a model itself | **guide + state, verified by Codebase; no model call** | H | agents resolve wrongly; mitigated by `--continue` verification | 04 §5.6, 10 §8 |
| DEC-0045 | architecture | Which repositories the update bot updates | custom property; list in the policy repo; both | **custom property `codebase` (`enrolled`/`paused`), then lock behind target; operator narrows only** | M | custom properties may not exist on every plan (to verify) | 09 §5.1 |

## Example files, ready to copy

```markdown
+++
id = "DEC-0006"
title = "One engine, no adapter interface; moon is an import and an optional export"
kind = "architecture"
supersedes = []                 # partial: DEC-0003's adapter clause is amended, not the direction
enforced_by = []
advisory = true
affects = ["DEC-0003", "INI-0003"]
recommendation = "b"
+++

## Context
DEC-0003 puts the engine behind an interface shared with a moon/proto adapter. Forgeron runs moon for `typecheck` only; its CI is a list of `bun run` scripts (design/06 §1).

## Options
- a. An `Engine` trait with a moon implementation and a native one.
- b. One engine; `codebase import moon` converts configuration once; `codebase export moon` is optional.

## Recommendation
b. The trait has one implementation meant to be deleted, constrains the contract to moon's semantics, and still requires installing moon and proto.

## Consequences
INI-0003 builds the runner directly. Users who want moon's cache keep it through `export moon` until INI-0004 passes its gate.
```

```markdown
+++
id = "DEC-0010"
title = "Level-2 rules are CEL expressions"
kind = "tech"
supersedes = []
enforced_by = []
advisory = true
affects = ["MIS-0005"]
covers = ["cargo:cel"]
evidence = []                    # bench:DEC-nnnn once Bench's verdict on BN-01 exists
recommendation = "a"
blocks = ["MIS-0005"]
+++
```

```markdown
+++
id = "DEC-0028"
title = "Telemetry is opt-in"
kind = "process"
supersedes = []
enforced_by = []                 # becomes a rule: a test asserting no network call without consent
advisory = true
affects = ["INI-0005"]
recommendation = "b"
+++
```

Once accepted, decisions that can be enforced should name their enforcement (Jig rule D-01 [I3]): DEC-0017 (waiver expiry) and DEC-0032 (pinning) are enforced by Codebase's own rules in its layers; DEC-0022 by the key golden test; DEC-0028 by a protected test; DEC-0031 by a base-layer rule.
