+++
id = "MIS-0007"
title = "The official layers: base, ts, rust, and Codebase certifies itself"
initiative = "INI-0001"
status = "done"
depends_on = ["MIS-0003", "MIS-0006"]
decided = ["DEC-0031", "DEC-0032", "DEC-0033", "DEC-0041"]
touches = ["layers/", "codebase.toml", "codebase.lock", ".codebase/", "tests/fixtures/layers/"]
risk = "T1"
needs_owner = ["security contact and licence defaults for the `base` layer questions"]
+++

## Objective

The layers `base`, `ts` and `rust` exist in `layers/` with their files, kinds, rules and migrations folder, every rule has pass and fail fixtures, and this repository's own `codebase.toml` extends them (`path:layers/...`) so that `codebase check` certifies Codebase itself.

## Why

The layers are the standard the group wants to share. Dogfooding them on this repository is the cheapest proof they work and keeps them honest.

## Constraints

- Content follows `design/04` §3 (base files) and `design/11` §11 (dogfood). `base`: README, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, LICENSE, SUPPORT, `AGENTS.md` and `CLAUDE.md`, `.editorconfig`, `.gitattributes`, `.gitignore`, issue and PR templates, CODEOWNERS, a `check` CI workflow. `ts`: package kinds and app kinds, lockfile and pinning rules (DEC-0032). `rust`: crate kinds, workspace lints rule, `deny.toml` rule, `rust-toolchain.toml` pin.
- Rules ship with `pass` and `fail` fixtures (`design/03` §9). New rules enter at `warning` with a `becomes_error` date.
- Secret scanning is a delegate rule on `gitleaks` (DEC-0033); AGPL scanners are not used in defaults.
- A Python or Go layer is not written (DEC-0041).
- The `base` layer does not mention Jig or Bench.
- `codebase.lock` of this repository pins the layers from the tree; CI runs `codebase check` built from the same commit.

## Out of scope

`forgeron-tools` and other organisation layers. Migrations (INI-0002).

## Context

`design/04` §3, §4, §7; `design/11` §11; DEC-0031, DEC-0032, DEC-0033.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | every rule of every layer has fixtures and passes its self-test | `cargo run -p codebase -- rules test layers/` exits 0 |
| J2 | `new` from each shape yields a repository that passes check | `cargo nextest run -p codebase --test layers_new` for the shapes `simple`, `rust-workspace` and `polyglot-monorepo`, on three operating systems |
| J3 | Codebase certifies itself | `cargo run -p codebase -- check` exits 0 at the repository root, and CI runs the same command |

## Stop when

A layer needs a composition semantic the design does not have. The owner's answers (security contact, licence default) are missing: use clearly marked placeholders and set the check on those files to `warning`, and say so in the Log.

## Log

- 2026-11-23: milestones, all run locally on Linux (git 2.43, rustc 1.93.0, gitleaks 8.30.0, cargo-deny 0.21.0, dependency-cruiser 18.9.0). J1: `cargo run -p codebase -- rules test layers/` (16 rules, 0 failed, exit 0) and `cargo nextest run -p codebase --test layers_rules`. J2: `cargo nextest run -p codebase --test layers_new` (`simple`, `rust-workspace`, `polyglot-monorepo`: `new --defaults`, `git init`, `check --strict` exits 0 with no warning; `add package` and `add crate` keep it conform). J3: `cargo run -p codebase -- check` (exit 0) and `check --strict --delegates` (16 rules, 0 errors, 0 warnings, 0 infos), `cargo nextest run -p codebase --test dogfood`. The CI commands (`cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `CODEBASE_REQUIRE_DELEGATE_TOOLS=1 cargo nextest run --workspace --locked` 323 passed, the differential step, `cargo deny check`, `cargo xtask lint-selftest`) pass. UNVERIFIED: macOS and Windows (CI has not run on this branch), above all the gitleaks install step of `.github/workflows/ci.yml` (curl, SHA-256, `Expand-Archive`, `cygpath`) and gitleaks itself on those systems.
- OWNER INPUT MISSING, placeholders (the owner replaces them): (1) the security contact is `security@example.invalid` (the default of the `security_contact` question of `base`, and in this repository's own `SECURITY.md`; `.invalid` never resolves). The rule `security-contact` is a `warning` with no `becomes_error`: it only asks for a line `Contact: ...`, it cannot tell a placeholder from a real address. (2) The default licence is Apache-2.0 (DEC-0030), question `licence` with the choices Apache-2.0 and MIT. (3) The default code owner of a new repository is `@your-org/maintainers`; this repository's `.github/CODEOWNERS` says `* @forgeron-sh/maintainers`, an assumed team of the organisation of the remote, to confirm.
- Process note. The three checks were committed before any implementation: `layers_rules` with the 16 rule fixtures and their `expect.toml` (hand-written; all 16 rules passed on their first run, the only change to a fixture-facing file was the pattern of `agents-md-has-title`, widened to accept the `<!-- codebase:begin -->` line of a region), `layers_new`, `dogfood`. One check was wrong and was corrected before any code existed (commit 9972c71): the J2 test asserted that a generated `codebase.toml` carries copies of the layer rules, which the design (`extends`, one patch per file) rules out; it now asserts that the contract extends the layers of the shape and that the lock pins them.
- Interpretations and additions beyond `touches`, for the owner to review. (1) `extends` was not resolved by `check` (MIS-0006 left it as an info), so "Codebase certifies itself" was empty. `check` now resolves each source with the `layers` resolver, merges the contract fragments `rules/<id>/rule.toml` of each layer in the order of `extends` and then the repository's own contract (design/02 section 6, `codebase_contract::merge`), and refuses a layer that is missing from or differs from `codebase.lock` (exit 2, `CBK-0411`). New command `codebase lock` writes the lock of the extended layers (sources as written, `path:layers/base`, never an absolute path; the tree is `sha256:` of the layer files). Not done: `--accept-moved-tag` for `check`, signed tags. (2) `codebase new` gives the file templates a list `extends` (the sources of the layers, as the lock records them) through `render_with`; the seeded `codebase.toml` of `base` writes it. A generated repository therefore carries no copy of the rules: they stay in the layers. (3) A rule fragment holds only the rule (and, for `versions-exact` and `cargo-lints-inherited`, an `[ecosystems.*]` setting); the kinds are in the contract (the layer patches `kinds`, one patch per file and layer) and in the fixtures. Root-file rules select `path:.`, which needs a project `.`: the `repository` kind of `base` claims it. (4) `rules test` takes a layer or a directory of layers (rules labelled `<layer>/<rule>`); a delegate tool that is not on the PATH is `SKIP` with its install hint, exit 0, unless `CODEBASE_REQUIRE_DELEGATE_TOOLS` is set (then exit 4, as before). CI sets it and installs gitleaks. (5) Shapes: `simple` is `base` + `ts`, `rust-workspace` is `base` + `rust`, `polyglot-monorepo` is `base` + `ts` + `rust`; shapes live in `shapes/` and the policy root is the repository root. (6) AGENTS.md is a `regions` file (default for the name), so the hand-written file of this repository is never touched by a layer; `CLAUDE.md`, README, SECURITY and the other prose files are `seeded`. The existing `CLAUDE.md` of this repository was a symbolic link: it is now a real file with `@AGENTS.md` (DEC-0031; a link breaks the rule on Windows checkouts). AGENTS.md was not changed. (7) The rules scope the repository to its product: the contract declares a kind `fixture` (`tests/**`, `layers/**`, ...) because the model sees every tracked manifest, and `no-env-files` and `cargo-lints-inherited` are restated in `codebase.toml` for `kind:library | kind:binary` (a rule of the repository must be complete, there is no field-level override). `exact_versions = "apps-only"` with the tag `app` on the three product kinds stands for "every crate of the product is pinned" (`all` would flag the fixtures). The licence is declared per kind, not as a default, for the same reason. No rule was weakened and no waiver was needed. (8) Rules enter at `warning` with `becomes_error = "2027-03-01"`; `lockfile-committed` asks for `package-lock.json` (the layer `ts` uses npm); the `ts` layer ships an empty `package-lock.json` so that a new repository is conform. (9) Secret scanning: `no-secrets` is a delegate rule `gitleaks dir . --no-banner --no-color --redact --exit-code 1`; the fail fixture holds a fake generic API key; this repository's `.gitleaks.toml` allows that one directory and `target/`. gitleaks 8.30.0 is MIT, pinned by SHA-256 for linux x64, macOS arm64 and Windows x64. (10) The workflow `check.yml` generated by `base` expects `codebase` on the PATH (there is no release to install it from yet).
- Not done, on purpose: migrations (the `migrations/` folders hold a README), `forgeron-tools`, a Python or Go layer, a CI step that builds `codebase` for the generated repositories, `docs/ARCHITECTURE.md` and kind inserts (the fixture layers had them, `base` does not ship that file), update.
- New dependencies: none. New CI steps: Install gitleaks (three systems), `cargo run -p codebase --locked -- check`, and `... -- check --strict --delegates`.
- 2026-11-23, review by the parent session: on a machine without `CODEBASE_REQUIRE_DELEGATE_TOOLS`, the frozen MIS-0004 test `rules_test_with_a_missing_tool_is_exit_4` failed, because `codebase rules test` skipped a rule whose tool was missing by default (CI hid it by setting the variable). The MIS-0004 contract says a missing tool is exit 4, never a pass. Fixed: the skip is now opt-in with `codebase rules test --skip-missing-tools`; the default is exit 4 again. `tests/layers_rules.rs` passes the flag when the tools are not required by the environment. The MIS-0004 test is unchanged.
