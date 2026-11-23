+++
id = "MIS-0008"
title = "Proof on a built example: an online shop"
initiative = "INI-0001"
status = "running"
depends_on = ["MIS-0004", "MIS-0007"]
decided = ["DEC-0002", "DEC-0007", "DEC-0012"]
touches = ["examples/shop/", "tests/expect/shop/", "tests/fixtures/shop-violations/", "docs/"]
risk = "T1"
needs_owner = []
+++

## Objective

Prove the whole v0 loop on a repository we build ourselves: a small online shop, polyglot, created with `codebase new` and `codebase add`, certified by `codebase check`, and then broken on purpose in a dozen ways, each of which `codebase check` must report exactly, with a fix text that works.

## Why

No existing repository of the owners is a fair test: they carry their own history and scripts. A constructed example is under our control, small enough to read, realistic enough to hit the cases that matter (several kinds, two ecosystems, dependency rules, licences, pinning, documentation), and it becomes the fixture for the update mission (INI-0002).

## The shop

`examples/shop/` is generated, never hand-edited, and committed so that its diff shows what the layers produce.

```text
shop/
  codebase.toml  codebase.lock  .codebase/answers.toml
  apps/storefront      TypeScript, the customer site       kind app
  apps/admin           TypeScript, back office             kind app
  apps/api             TypeScript, HTTP API                kind app
  packages/catalog     TypeScript, products and prices     kind package
  packages/ui          TypeScript, shared components       kind package
  crates/pricing       Rust, discount and tax computation  kind crate (a Cargo workspace member)
  docs/ARCHITECTURE.md lists every project
```

Contract of the shop (kept short on purpose, it is the product demo): kinds by glob; `apps` are never depended on; `storefront` may depend only on `catalog` and `ui`; `admin` may also depend on `api` types; `pricing` is depended on only by `api` through a declared cross-ecosystem edge; licences by folder; exact pinning rules; every project mentioned in `docs/ARCHITECTURE.md`; secrets scan delegated to gitleaks when present.

## Constraints

- The example is produced by `codebase new shop --shape polyglot-monorepo --layer ts --layer rust` followed by `codebase add` calls, with a script (`cargo xtask shop`) that regenerates it. A test fails when the committed tree differs from a fresh generation (it also proves rendering determinism end to end).
- Violations are small patches under `tests/fixtures/shop-violations/<name>/` applied to a temporary copy, never to the committed tree. At least these twelve, each with the expected findings stored in `tests/expect/shop/<name>.json`: an app imported by a package (`deps.rule`), `storefront` depending on `admin`, a missing `README.md` in a package, a project absent from `docs/ARCHITECTURE.md`, a wrong licence in a folder, a `^` version in an app, an unpinned Rust toolchain, an unclassified directory, an expired waiver, a waiver on a locked rule, a committed `.env`, a bad commit message in `--staged` mode.
- Each violation has a fix that works: after applying the printed fix (or `codebase check --fix` when the fix is "create from layer"), `codebase check` is green again; a test asserts this.
- The Rust-only case is covered by a second generated repository, `examples/shop-rust/` (only `crates/*`), to prove the same contract with a different layer.
- Import rules between TypeScript projects that go finer than manifests are a delegate rule on dependency-cruiser (DEC-0012), exercised when the tool is on `PATH` and skipped with a visible notice otherwise (exit code 4 in strict mode).
- Performance: `codebase check` on the shop stays under 300 ms warm, measured in the test and reported, not asserted against flaky runners (assert under 2 s).

## Out of scope

Replacing anything in the owners' own repositories. Python and Go. The update flow (INI-0002 reuses this example).

## Context

`design/12` §3; `design/02` §3, §4; `design/03` §3; `design/10` §1 (the first ten minutes: this example is the transcript of that page made executable).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the shop is generated and conformant | `cargo xtask shop --check` exits 0 (fresh generation equals the committed tree) and `cargo run -p codebase -- check` inside `examples/shop` exits 0 |
| J2 | every injected violation yields exactly the expected findings | `cargo nextest run -p codebase --test shop_violations`: twelve cases, exact findings compared to `tests/expect/shop/*.json`, then the fix is applied and the check is green |
| J3 | the Rust-only repository passes with the `rust` layer | `cargo nextest run -p codebase --test shop_rust` |
| J4 | the first ten minutes are real | `cargo nextest run -p codebase --test first_ten_minutes`: `new`, `check`, `add package`, `check` run in a temp directory and match the transcript of `design/10` §1 on every command's exit code and first output line |
| J5 | the initiative's exit criteria are checked one by one | the Log lists INI-0001's four exit criteria with the evidence for each; the owner reads it |

## Stop when

A violation cannot be expressed with the specified rule levels without a code-level import graph (DEC-0012): record it and ask. A fix cannot be made to work without a design change.

## Log

(empty)
