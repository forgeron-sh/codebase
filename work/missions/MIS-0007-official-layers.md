+++
id = "MIS-0007"
title = "The official layers: base, ts, rust, and Codebase certifies itself"
initiative = "INI-0001"
status = "running"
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

(empty)
