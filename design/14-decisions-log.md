# 14. Decisions log

## How this log maps onto the work process

A decision is a Markdown file `work/decisions/DEC-nnnn-<slug>.md` with TOML front matter (`id`, `title`, `kind`, `status`, `supersedes`, `affects`); the process is in `work/README.md`. This log is the readable table of those files. Statuses are in the files, not here; on 2026-11-23 the decisions needed by INI-0001 and the update and fleet design were accepted (see each file), the rest stay `proposed` until their initiative starts. A `tech` decision is accepted when its spike (a technology check, TC-nn in `design/11` §12) passes, or when the owner records that a small utility needs no spike.

Status on 2026-11-23: **accepted** DEC-0001 to DEC-0004, DEC-0006 to DEC-0010, DEC-0012 to DEC-0017, DEC-0030 to DEC-0033, DEC-0035, DEC-0036, DEC-0039, DEC-0041, DEC-0044 to DEC-0049, DEC-0051, DEC-0052, DEC-0053 to DEC-0055 (2026-12-03, by delegation), DEC-0056 to DEC-0064 (2026-12-04, by delegation; DEC-0060 supersedes DEC-0022 and DEC-0064 supersedes DEC-0024, whose files are set `superseded` by the bookkeeping), DEC-0065 and DEC-0066 (2026-12-05, by the owner; they supersede DEC-0052 and DEC-0064, whose files are set `superseded`), DEC-0018, DEC-0019 (2026-11-26), DEC-0020, DEC-0021, DEC-0023 (2026-11-28). **Withdrawn** DEC-0005, DEC-0037, DEC-0038, DEC-0040. All others stay **proposed** until their initiative starts: DEC-0011, DEC-0022, DEC-0024 to DEC-0029, DEC-0034, DEC-0042, DEC-0043, and DEC-0050 (written for INI-0002, waiting for the owner). The `status` field of each file is the authority.

Column "Rev." is reversibility: H high (cheap to undo), M medium, L low (expensive once users depend on it).

## Existing decisions, with this study's position

| Id | Title | Study's position |
| --- | --- | --- |
| DEC-0001 | Name Codebase, CLI `codebase` | Accepted 2026-11-23 (the product is Codebase; replaces the working name Hallmark); DEC-0005 withdrawn |
| DEC-0002 | Contract of a repository, not a build system | Accepted; sharpened by DEC-0006, DEC-0024 |
| DEC-0003 | Execution embedded; moon/proto as migration adapter | Accepted as a direction; the adapter is replaced by `import moon` (DEC-0006) |
| DEC-0004 | One static Rust binary with strict lints | Accepted; licence settled by DEC-0030 |

## New decisions

| Id | Kind | Question | Options | Recommendation and rationale | Rev. | Revisit trigger | Affects / file |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DEC-0005 | process | Public name | a. keep Hallmark; b. rename before public release; c. rename later | **b**: npm/crates/PyPI taken, 59k-star agent skill, HALLMARK+ in classes 9/42 (secondary) [X1]–[X5]; codename until then; all strings from one constant | M | clearance result | DEC-0001; 13 §N |
| DEC-0006 | architecture | Engine behind an adapter interface? | a. trait with moon + native; b. one engine, `import`/`export moon` | **b**: one-use abstraction (Fonderie rule 9 [I2]); moon barely used in Forgeron [I1] | H | a paying moon user refusing to migrate | supersedes part of DEC-0003; 06 §1 |
| DEC-0007 | architecture | Duplicate or read native manifests? | a. declare everything; b. read manifests, declare only what they cannot state | **b**: avoids turbo's manual sync problem [T14]; model built from git index + manifests, no resolver | L | a manifest family proves unparseable | 02 §1, 03 §2 |
| DEC-0008 | architecture | Task definition format | a. new; b. moon's; c. Assay's `checks.toml` vocabulary, `checks.toml` read as tasks | **c**: already the format of Fonderie [I2] | M | Fonderie changes the format | 02 §3.8, 16 |
| DEC-0009 | architecture | Rule levels | a. L1 only; b. L1+L2+L3 at once; c. L1+L2 now, L3 on evidence, delegate rules | **c** | H | 3 rules need L3; or no L2 rule after 3 months | 03 §3 |
| DEC-0010 | tech | L2 language | CEL, Starlark-only, regorus, none | **CEL** (`covers = ["cargo:cel"]`), evidence pending TC-01; hypothesis ring trial | H | TC-01 verdict | 03 §4 |
| DEC-0011 | tech | L3 language | Starlark, Rhai, WASM, JS | **Starlark** (`cargo:starlark`), later; TC-02; hypothesis assess | H | TC-02 | 03 §4 |
| DEC-0012 | architecture | Parse source for import graphs? | a. tree-sitter now; b. delegate and certify, revisit on demand | **b**: Forgeron's import rules are folder-level, need module resolution [I1] | H | 3 repos need "neutral entry" rules; a language without a tool | 03 §5 |
| DEC-0013 | tech | Template engine | MiniJinja, Tera 2, handlebars, own | **MiniJinja** (`cargo:minijinja`), deterministic + golden corpus; TC-03 | M | TC-03; maintainer risk | 04 §2 |
| DEC-0014 | architecture | Update algorithm | a. 2-way overwrite; b. Copier-style regenerate + 3-way, per-file ownership, recorded hashes | **b** [X57] | L | merge success < 80 % in fleet updates | 04 §5 |
| DEC-0015 | architecture | Layer distribution | git+tags, OCI, registry, packages | **git, pinned by commit + tree hash**; OCI later | M | enterprise mirroring need | 04 §6 |
| DEC-0016 | architecture | Inheritance | flat; org > repo > project with locked keys | **hierarchy with `locked`**, provenance via `explain` [M8][SS1] | M | | 02 §6 |
| DEC-0017 | process | Waivers | free-form; must expire, owner, locked rules unwaivable | **must expire (default max 90 days), owner required** | H | | 03 §7 |
| DEC-0018 | architecture | Toolchain ownership | own all; delegate all; own simple + delegate Rust/Go/Python | **own Node/Bun/Deno/binaries; rustup, GOTOOLCHAIN, uv delegated** [X20][X21][X18] | M | rustup stagnates; signed Rust downloads required [X22] | 05 §2 |
| DEC-0019 | architecture | Tool manifests and lock | own; aqua runtime; proto plugins | **own format close to proto v2 + aqua importer; lock per platform with sha256/provenance** [X7][X9][X11] | M | TC-09 shows maintenance burden | 05 §3, §5 |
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
| DEC-0037 | architecture | Shared files with another tool | Codebase owns AGENTS.md; the other tool owns it; regions | withdrawn (Jig is no longer a dependency); the marked-region rule stays in 04 §4 | H | | 04 §4 |
| DEC-0038 | architecture | Shared code with other tools | none; publish pure model crates + `workspace --json` | withdrawn; `codebase-contract` and `codebase-model` stay pure, publishing is decided later | M | | 11 §3 |
| DEC-0039 | process | Error standard | | **code, what, why, fix, docs, location** | H | | 10 §4 |
| DEC-0040 | process | Fix kinds of DEC-0001/DEC-0004 | | **rewrite as `process`/`architecture`** | H | | 13 I7 |
| DEC-0041 | product | Language layer order | all four; TS+Rust first | **TS + Rust; Python, Go on first external request** | H | external request | 13 I10 |
| DEC-0042 | process | Release engineering | | **attestations + minisign + SBOM + reproducible-rebuild job; dist pending TC-20** [X61][X62] | M | | 11 §9 |
| DEC-0043 | architecture | Ownership of task execution across the group | Codebase local, Assay sandboxed; or one engine | **Codebase = local runner; Assay = sandboxed evidence; shared format + key spec doc** (owner + Fonderie decision) | L | Fonderie prefers to reuse Codebase's engine | 13 I1, 16 §3 |
| DEC-0044 | architecture | Agent handoff for conflicted updates | none; guide + state for an agent; Codebase calls a model itself | **guide + state, verified by Codebase; no model call** | H | agents resolve wrongly; mitigated by `--continue` verification | 04 §5.6, 10 §8 |
| DEC-0045 | architecture | Which repositories the update bot updates | custom property; list in the policy repo; both | **custom property `codebase` (`enrolled`/`paused`), then lock behind target; operator narrows only** | M | custom properties may not exist on every plan (to verify) | 09 §5.1 |
| DEC-0046 | tech | Git access (TC-05) | git subprocess; gix 0.90.0 | **git subprocess** (gix faster, 1.0 ms against 3.7 ms for 5,000 files, but 171 crates and unverified on macOS and Windows) | H | a measurement above budget on a very large repository | 11 §12 |
| DEC-0047 | tech | Template engine, outcome of TC-03 | MiniJinja 3.1.0, Tera 2.4.0, handlebars | **MiniJinja 3.1.0**; Copier compatibility gate not met (6 of 10 identical, 7 with pycompat; no candidate better) | M | Copier compatibility becomes a goal | 04 §2 |
| DEC-0048 | tech | Format-preserving edits (TC-07) | regenerate; toml_edit; jsonc-parser | **toml_edit 0.25.20 and jsonc-parser 0.34.0**; 504 TOML and 480 JSON manifests round-trip | H | an edit beyond set and merge | 04 §4 |
| DEC-0049 | tech | Level-2 rules after TC-01 failed its speed gate | keep CEL and amend the gate; drop level 2; more level-1 primitives | **keep `cel` 0.16.0, gate amended** (100,000 trivial evaluations and the ten hard rules each under 150 ms on one thread), chosen by the owner | H | the amended gate fails, or a result cache is not enough | 03 §4 |
| DEC-0050 | architecture | The old version of a `path:` layer during an update | two-way fallback; lock records the enclosing git commit; machine store by tree hash | **two-way fallback now (design/04 §5.4), the git commit later if wanted**; proposed, the owner decides | H | three-way updates wanted for repositories with `path:` layers | 04 §5, §6 |
| DEC-0051 | tech | Three-way text merge (TC-04) | git `merge-file` subprocess; diffy 0.5.2; imara-diff 0.2.0 with an own diff3 | **imara-diff 0.2.0 with an own diff3** (1,000 of 1,000 cases identical to git; diffy 984, with 4 conflict disagreements; git 2.4 s for 1,000 merges) | H | merges differ from git on real updates, or imara-diff is unmaintained | 04 §5.2 |
| DEC-0053 | process | INI-0006 split: the CI half becomes INI-0010 | keep one initiative; split by dependency on the cache | **split**: INI-0006 remote cache, INI-0010 CI reporting and observe (starts now), by the owner's delegation 2026-12-03 | H | the CI half needs the key or the restore path | 12 §3 |
| DEC-0054 | architecture | A key and a record the remote can carry | two keys (local, REAPI); one key, one record | **one key (a `.codebase/key` blob in the REAPI input root), the record is a REAPI `ActionResult`**, by the owner's delegation 2026-12-03 | L | the encoding check of INI-0004's first cache mission fails | 06 §4, 08 |
| DEC-0055 | process | Who builds `--affected` | INI-0004; first mission of INI-0006 | **INI-0004, as MIS-0039, before the cache gate**, by the owner's delegation 2026-12-03 | H | it needs the cache key after all | 06 §9 |
| DEC-0056 | process | Order after INI-0011; MIS-0045 | cache first; graph first; both at once / absorb MIS-0045; keep it; depend on it | **INI-0012 (graph) first, then INI-0004 keyed on its task instances; MIS-0045 stays in INI-0011**, by delegation 2026-12-04 | H | MIS-0045's owner input settled before MIS-0053 | 12 §3.5 |
| DEC-0057 | architecture | Workflow graph syntax and semantics | `design/06` §14 ordered list; `needs` between string or table steps, gates; a CI-like language | **string or table steps (`id`, `targets`, `needs`), barriers, gates, step states mapped to GitHub conclusions**, by delegation 2026-12-04 | M | an order `needs` cannot say; a step on another's failure | 06 §14 |
| DEC-0058 | architecture | `matrix` and `when` | no matrix; project, platform and literal axes; GitHub's matrix / CEL; own grammar; none / plan time; run time; CI only | **axes `project`, `platform`, literal (4 axes, 256 instances), `when` in CEL evaluated by `codebase-plan` at plan time over declared names only**, by delegation 2026-12-04 | M | `include`/`exclude` or outcome conditions needed | 06 §14 |
| DEC-0059 | product | How a workflow run is reported | per-task summary; per-step checks (terminal, Markdown, JSON, Checks API); check runs only | **one line per step instance, live and final, `--report-md`, `steps` in the run JSON, `--checks github` without task logs**, by delegation 2026-12-04 | H | task logs wanted in check runs | 06 §16, 08 §5.1 |
| DEC-0060 | architecture | The task key, schema 1 | SHA-256; BLAKE3 / needs only; dependency projects / second glob engine; keyless | **SHA-256, canonical encoding, `dep_projects` as `--affected` reads them, keyless when an input cannot be read, whole lockfiles**; supersedes DEC-0022, by delegation 2026-12-04 | M | hashing > 10 % of a warm no-op; a false hit traced to a missing component | 06 §4 |
| DEC-0061 | architecture | Store layout and eviction | root or `cache/`; SQLite or none; sampled or full verification; size, LRU, never | **`$CODEBASE_HOME/cache`, records last, every restored blob verified, LRU records then mark and sweep, no database**, by delegation 2026-12-04 | M | restores slower than runs; multi-user hosts | 06 §5 |
| DEC-0062 | architecture | Cache and strict environment | hash everything; declared values and names; refuse `pass` | **`hashed` values (as digests), Codebase's variables and `pass` names in the key; allowlist out; `codebase:check` never cached**, by delegation 2026-12-04 | H | a false hit traced to an allowlist variable | 06 §4 |
| DEC-0063 | architecture | What a hit skips | outputs only; any keyed task; verify every hit | **any keyed task: no process, slot or timeout; outputs restored and logs replayed; never failures, flaky, C7, overlapping outputs, observe**, by delegation 2026-12-04 | H | cached failures or large outputs needed | 06 §6, §11 |
| DEC-0064 | process | When the cache ships | as DEC-0024 read; opt-in before the soak; on now | **opt-in (`--cache`, machine config) with `explain hash` and `--summarize` before the soak; on by default after 8 clean weeks**; supersedes DEC-0024, by delegation 2026-12-04; **superseded by DEC-0066** | H | the soak passes, or two resets | 06 §15, 12 §6 |
| DEC-0065 | process | How a mission is run | lanes (DEC-0052); one review | **one thread per mission, one fresh review, one targeted fix round, the full gate once in CI, contracts linted before `ready`; no lanes**; supersedes DEC-0052, owner 2026-12-05 | H | a defect a second review round would have caught reaches `main` | work/FLOW.md |
| DEC-0066 | product | When the cache is on by default | after 8 clean weeks (DEC-0064); once green | **on by default once the tests and the corpus are green; off by `--no-cache`, machine config, or a `codebase.toml` setting that can only turn it off**; supersedes DEC-0064, owner 2026-12-05 | H | a false hit on the weekly corpus | 06 §15 |
| DEC-0067 | product | A git hook is a workflow | command lists; workflow with hook context | **workflow with a hook context; hooks advisory, CI is the gate** | M | snapshot cost over budget | 17 |
| DEC-0068 | architecture | Hook dispatcher | per-tool scripts; one dispatcher | **one `sh` dispatcher, coexists, no network** | H | a GUI ignores sh hooks | 17 §5 |
| DEC-0069 | architecture | Secrets tool slot | fixed gitleaks; swappable slot; built-in | **swappable slot, gitleaks today, Betterleaks by spike** | H | spike result | 17 §7.2 |
| DEC-0070 | architecture | Dependency health | build; delegate; delegate and generate SBOM | **delegate audit, SBOM from the model** | H | model lacks transitive data | 18 |
| DEC-0071 | product | Capabilities and engines | fixed tools; capabilities with engines | **required capabilities, interchangeable pinned engines** | M | two engines cannot share a type | 19 |
| DEC-0072 | architecture | Engine configuration | files in the repository; rendered at run time | **rendered under `.codebase/`, native escape hatch** | H | native settings are the majority | 19 §5 |
| DEC-0073 | architecture | Diagnostic type | per-tool output; one type | **one `Diagnostic`, `Finding` is its projection** | H | normalised ids mislead | 19 §6 |
| DEC-0074 | product | Editor and agent surfaces | LSP first; CLI and MCP first | **CLI, MCP, compat mode, LSP proxy on a measured spike** | H | spike result | 19 §9 |
| DEC-0080 | product | Long-running tasks | refuse them; run them with no readiness; `persistent` + `ready_when` table | **services wait for ready, never cached, `interactive` owns the terminal** | H | a probe kind is missing | 06 §13 |
| DEC-0081 | process | Work method | DEC-0065 flow; Nanofactory 0.3 | **Nanofactory 0.3, proposed** | M | a defect on a mission without trigger | work/ |

## Example files, ready to copy

```markdown
+++
id = "DEC-0006"
title = "One engine, no adapter interface; moon is an import and an optional export"
kind = "architecture"
supersedes = []                 # partial: DEC-0003's adapter clause is amended, not the direction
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
affects = ["MIS-0005"]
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

Once accepted, decisions that can be enforced should name their enforcement: DEC-0017 (waiver expiry) and DEC-0032 (pinning) are enforced by Codebase's own rules in its layers; DEC-0022 by the key golden test; DEC-0028 by a protected test; DEC-0031 by a base-layer rule.
