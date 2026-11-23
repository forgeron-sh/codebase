+++
id = "MIS-0005"
title = "Level-2 rules: CEL expressions"
initiative = "INI-0001"
status = "ready"
depends_on = ["MIS-0003"]
decided = ["DEC-0009", "DEC-0010", "DEC-0049"]
touches = ["crates/codebase-rules/", "tests/fixtures/rules/", "deny.toml", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

A rule can be an expression over the workspace model, with a documented API (`api = 1`), evaluated with bounded time and no I/O.

## Why

Level 1 covers most rules. A short expression covers the next ones ("an app never depends on another app unless tagged") without a scripting language.

## Constraints

- The API a rule sees is the one of `design/03` §4.1: projects, kinds, tags, edges, file existence and file contents through `FileSource`. Nothing else.
- Evaluation cannot loop, allocate without bound or touch I/O; an expression that errors is a finding at the rule's severity with the error position, not a crash.
- The expression language is versioned (`api = 1`) so a later version does not change old rules.

## Spikes

- **TC-01 L2 language.** Baseline: level 1 only. Candidate: the `cel` crate (and `cel-interpreter` if that is the maintained one). Task: write ten hard project-level rules in CEL: the project-level rules of the worked examples in `design/02` §4 and §5, plus those of the shop contract of MIS-0008. Pass: at least 9 of 10 expressible, evaluation within the gate amended by DEC-0049 (100,000 trivial evaluations under 150 ms on one thread, the ten hard rules under 150 ms), licence permissive, no unsafe needed in our code, error positions available. If CEL fails, evaluate regorus once; if that fails too, stop (DEC-0010 is revisited, level 2 is dropped from v0).

## Out of scope

Level 3 (Starlark), WASM plugins.

## Context

`design/03` §3.3, §4, §4.1; DEC-0010.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the spike is run and recorded | the Log holds the table of the ten rules and the measured times; DEC-0049 holds the exact crate version and the measured times; DEC-0010 is not edited |
| J2 | expressions evaluate over the model with errors reported as findings | `cargo nextest run -p codebase-rules --test cel`: the ten rules, an infinite-loop attempt, an expression with a type error, a rule using an API field that does not exist (error names the field) |
| J3 | self-tests cover L2 rules like L1 rules | `cargo run -p codebase -- rules test tests/fixtures/rules/` exits 0 with L2 fixtures included |

## Stop when

The spike fails.

## Log

- 2026-11-23: **BLOCKED by the spike TC-01. Neither `cel` nor `regorus` meets the gate "evaluation of 1,000 rules over 100 projects under 50 ms". No milestone was started, no code was written, DEC-0010 is untouched (the "revisit when the TC-01 spike fails" of its own text applies: the owner decides).** Run on Linux x86_64, 4 cores, rustc 1.93.0, cargo-deny 0.21.0; macOS and Windows not run. The harnesses were throwaway Rust programs outside the repository (they are not in `touches`); the method is described here so that a re-run is possible.
- Which crate. `cel` 0.16.0 (2026-11-14, MIT, repository cel-rust/cel-rust, declared MSRV 1.86) is the maintained one. `cel-interpreter` stopped at 0.10.0 (2025-07-25): it is the earlier name of the same project. Built with `default-features = false, features = ["regex"]` (the defaults add `chrono` and base64 encoders). Versions 0.16.0, 0.15.0 and 0.14.5 build on rustc 1.93.0 (the three that were tried; none needed an older exact version). Tree: 36 crates.
- Gates other than speed. Licence: MIT; `cargo deny check licenses` with the repository's allow list passes for the whole tree (Apache-2.0, MIT, BSD-3-Clause for `antlr4rust`, Unicode-3.0, and `Unlicense OR MIT` for `aho-corasick`, `byteorder`, `memchr`, as already in the tree through `regex`). Unsafe: our code needs none; the `unsafe` blocks are inside `cel` (its generated ANTLR parser, `parser/gen/celparser.rs`), which `unsafe_code = "forbid"` of the workspace does not reach. I/O: none in the language; `env('HOME')` is `UndeclaredReference`; a file can only be reached through functions the host registers. Termination: no recursion, no user functions, no loops except the comprehension macros; the crate has an evaluation budget, `RuntimeOptions::with_max_iterations` on the `Env` (counts comprehension iterations, nested ones included, fatal and not absorbed by `||`), a wall-clock `Interrupt` (`Deadline`), and parser limits (`max_recursion_depth`, default 96, `max_expression_node_count`). Measured: four nested `all` over 1,200 files, budget 200,000, fails with `IterationBudgetExceeded` in 35 ms (release); the same over the 100 projects in 187 ms. Error positions: a parse error carries line and column and a snippet (`ERROR: <input>:1:13: Syntax error: mismatched input '<EOF>' ...`), `Program::source_info().offset_for(id)` gives the offsets of the nodes; a runtime error does NOT carry a position (`NoSuchKey("nope")` names the field, `UnsupportedBinaryOperator("add", Int(1), String("a"))` names the types, neither says where), so a position for a missing field would need a walk of the expression for the `Select` of that name. Partial pass.
- Expressibility, 10 of 10 (the gate wants 9). Three rules of `design/02` use names the model of `design/03` §4.1 does not have today (`project.deps`, `manifest.cargo...`, `project.licence.effective`): the model keeps no parsed manifest, no licence and no owners, so they are written with `ws.read_json` / `ws.read_toml`. In CEL, `ws.projects`, `ws.edges`, `ws.files` can be plain variables (a qualified name resolves through a `VariableResolver`, without copying) and `ws.read(path)`, `ws.read_json(path)`, `ws.read_toml(path)`, `ws.exists(path)` namespaced functions. The `FileSource` trait is not `Sync` and a `VariableResolver` must be, so a lazy read needs two passes (the first records the files asked for, the host reads them, the second evaluates).

| # | Rule (source) | Selector | CEL |
| --- | --- | --- | --- |
| 1 | `workspace-lints-inherited` (design/02 §5) | `lang:rust` | `ws.read_toml(project.id + '/Cargo.toml').lints.workspace == true` |
| 2 | `runtime-is-neutral-by-tag` (design/02 §3.10) | `tag:neutral` | `!has(ws.read_json(project.id + '/package.json').dependencies) \|\| ws.read_json(project.id + '/package.json').dependencies.all(k, !k.startsWith('node:'))` |
| 3 | `published-packages-have-exports` (design/03 §3.3) | `kind:package` | `has(ws.read_json(project.id + '/package.json').exports) && 'dist' in ws.read_json(project.id + '/package.json').files` |
| 4 | `agpl-only-in-apps` (design/03 §3.3) | all | `project.kind == 'app' \|\| !has(ws.read_json(project.id + '/package.json').license) \|\| ws.read_json(project.id + '/package.json').license != 'AGPL-3.0-only'` |
| 5 | `apps-are-leaves` (shop, MIS-0008) | `kind:app` | `!ws.edges.exists(e, e.to == project.id)` |
| 6 | `storefront-sees-catalog-and-ui` (shop deps rule) | `path:apps/storefront` | `ws.edges.filter(e, e.from == project.id).all(e, e.to in ['packages/catalog', 'packages/ui'])` |
| 7 | `pricing-only-through-api` (shop deps rule) | `path:crates/pricing` | `ws.edges.filter(e, e.to == project.id).all(e, e.from == 'apps/api')` |
| 8 | `documented-in-architecture` (design/02 §3.10, shop) | all | `ws.read('docs/ARCHITECTURE.md').contains(project.id)` |
| 9 | `package-has-tests-and-no-env` (shop `requires` and `forbids`) | `kind:package` | `ws.files.exists(f, f.startsWith(project.id + '/tests/')) && !ws.exists(project.id + '/.env')` |
| 10 | `app-depends-on-app-only-if-tagged` (the example of the mission's "Why") | `kind:app` | `'may-depend-on-apps' in project.tags \|\| ws.edges.filter(e, e.from == project.id).all(e, !(e.to in ws.projects.filter(p, p.kind == 'app').map(p, p.id)))` |

- Speed (release unless said; 100 projects = 34 apps, 33 packages, 33 crates, 300 edges, 1,200 files; every rule compiled once; the context of a project built once, 100 evaluations of 1,000 programs = 100,000 evaluations; `cel` 0.16.0). Compile 1,000 rules: 52 to 90 ms (debug 422 ms). **Trivial rules** (three expressions on the fields of `project`): 103 to 110 ms on one thread (debug 1.10 s), 31 ms on four threads. **Cheap mix** (rules 1 to 4 and 8: manifests and one document): 578 to 591 ms on one thread (debug 4.29 s), 230 ms on four threads (the deep copy of a `read_json` result at every call dominates). **The ten rules, each on all 100 projects** (1,000 evaluations): 224 ms (debug 2.03 s). **The ten rules, each on the projects its selector picks** (369 evaluations): 93 to 104 ms (debug 751 ms), so 1,000 rules of that kind would take 9 to 10 s; rules 5, 9 and 10 scan the edges or the files for every project (rule 10 nests a scan of the projects in a scan of the edges: 1.8 ms per project). A first version that registered `ws.projects()` and `ws.edges()` as functions copied the whole list at each call: 359 s in debug for the 100,000 evaluations; they must be variables. The floor of the interpreter is about 1 microsecond per evaluation, so 100,000 evaluations in 50 ms (0.5 microsecond each) cannot be met by `cel` on one thread, even with the cheapest rules; the gate is met only by trivial rules on four threads (31 ms).
- regorus, evaluated once as the mission says. 0.15.0 and 0.14.1 do not build on rustc 1.93.0 (their tree needs rustc 1.95: `lock_api` 0.5.0, `parking_lot` 0.13.0, `ohno` 0.5.4, `msvc_spectre_libs`); 0.12.0 does (53 crates, MIT AND Apache-2.0 AND BSD-3-Clause, `cargo deny` passes for the tree). With `default-features = false, features = ["std", "arc"]`: 1,000 trivial rules (one package each, `deny contains msg if { input.project.kind == "app"; input.project.id != "apps/p0" }`) over 100 inputs, evaluated by `eval_rule`: **100,000 evaluations in 624 ms**, six times slower than `cel` on the same work. It fails the gate too, and `design/03` §4 already finds its mental model wrong for "list files and compare". I did not write the ten rules in Rego: the speed gate is failed by an order of magnitude, nothing would change.
- What the owner can decide (I did not, the README forbids working around a failed spike and the contract is frozen). (a) Keep CEL and change the gate: the numbers support "100,000 evaluations of trivial rules in under 150 ms on one thread, 50 ms on four; the ten hard rules each on the projects their selector picks in under 150 ms", and the design already plans rayon and a result cache by `(rule hash, model slice hash)` (design/03 §10), which makes unchanged rules cost nothing on the second run. Then MIS-0005 re-runs from J1 with a new DEC (`kind = "tech"`, `cel` 0.16.0 pinned, no default features). Things to settle then: whether `manifest`, `project.deps`, `project.licence`, `project.owners` of design/03 §4.1 are added to the model (cheap and zero-copy if bound as variables before evaluation) or dropped in favour of `ws.read_*`; how a runtime error gets a position; the iteration budget (200,000 behaved well). (b) Keep the gate and drop level 2 from v0, as the contract says: `expr` rules stay reported as CBK-0340 "not evaluated", which is already the behaviour on `main`. (c) Level 1 gets the three or four primitives the ten rules show are missing, for example `deps.rule` on kinds already covers rules 5 to 7.
