# MIS-0091 report (coder)

Status: `blocked` on the last line of J4. Everything else is built, tested and committed.

## What was built

- `max_size = { bytes, paths? }` and `forbids_content = { regex, paths?, per? }` in the contract (`crates/codebase-contract/src/schema.rs`, `validate.rs`), one of the level 1 primitives of a rule, in `schema/codebase-1.json`.
- Their evaluation in `crates/codebase-rules/src/scan.rs`, codes `CBK-0324` (size) and `CBK-0325` (content). `forbids_content` matches the bytes of a file with `regex::bytes` (a file that is not UTF-8 is matched as bytes), skips a file with a NUL byte in its first 8 KiB, and reports the 1-based line where the first match starts, never the matched text. A regex that does not compile is `CBK-0301`, exit 2.
- Three rules in `layers/base/rules/` (`max-file-size`, `no-conflict-markers`, `no-private-key`), each a warning that becomes an error on 2027-03-01, with `message`, `fix`, `pass/`, `fail/` and `expect.toml`; `layers/base` is 1.5.0 with a changelog entry; `codebase.lock` of the root and of both examples regenerated (`cargo xtask shop`: only the lock files changed).
- `docs/rules.md` (new, there was no page for the primitives) and a note in `design/17` section 8.

## Milestones and checks

| Line | Check | Result |
| --- | --- | --- |
| J1 the primitives parse and are in the schema | `cargo test -p codebase-contract` (`rules_primitives`, `json_schema`) | pass |
| J2 the primitives evaluate | `cargo test -p codebase-rules --test content_rules` (18 tests: at and over the limit, `paths`, first, middle and last line, no match, binary skipped, non-UTF-8 matched, 1-based line, no matched text, a regex that does not compile) | pass |
| J3 the three rules | `codebase rules test --skip-missing-tools layers/base/rules` (3 new rules ok, `no-secrets` skipped, gitleaks absent), `rules_selftest`, `layers_rules` | pass |
| J4 the layer and the examples are in step | `base_layer_update`, `dogfood`, `rust_layer_update`, `shop_*`, `update_*` and the other tests that follow the tree, `cargo xtask shop` (committed, only locks changed) | pass |
| J4 `codebase check --strict` on this repository exits 0 | `cargo run -p codebase -- check --strict` | **fails, 15 warnings, see below** |

`cargo xtask shop --check` was not run separately: `cargo xtask shop` was run and its diff committed.

## Blocked

Stop condition 1. `codebase check --strict` prints 15 warnings from the new rules, on files that are fixtures:

- `no-conflict-markers`: `tests/fixtures/merge/{adjacent,common-prefix-trimmed,conflicts-joined,conflicts-separate,crlf-yours-conflict,deleted-vs-edited,empty-base,file-both-created,final-newline-conflict,overlapping}/markers` and `tests/expect/update/conflict-markers.md`. They are conflict blocks on purpose, for the merge and update tests, and cannot change.
- The fail fixtures of the rules themselves: `max-file-size/fail/big.txt`, `no-conflict-markers/fail/notes.txt`, `no-private-key/fail/id_rsa` and `deploy.pem`.

The contract says the `fixture` kind scopes them out. It does not: a rule with `for = "*"` selects the fixture projects of `layers/**` too, and `tests/fixtures/merge/**` is no project, so those files belong to the root project (kind `repository`). The repository already meets this for `no-env-files`, which `codebase.toml` overrides. The way out needs a change to `codebase.toml`, which is not in `touches`. A proposal for the owner, in `codebase.toml`, after `no-env-files`: three `[[rule]]` blocks with the ids and primitives of the layer and, for the two content rules, `paths = ["!tests/fixtures/**", "!tests/expect/**", "!layers/**"]` (for `max_size`, `paths = ["!layers/**", ...the five exclusions of the layer]`). Then `codebase check --strict` should exit 0. I did not do it: the contract forbids widening `touches`.

## Decisions where the mission left room

- `paths` accepts globs that start with `!` as exclusions (the convention of `inputs` and `outputs`); the mission asks `max-file-size` to ignore lock files and snapshots, which needs it. A glob without a `/` stands for that name at any depth, as `forbids` does.
- A file belongs to its nearest project, so a file of `apps/web` is not reported again for `.`.
- `per` is an enum with one value, `file`, optional.
- The conflict rule's regex is `(?m)^<<<<<<< [^\n]*\n(?:[^\n]*\n)*?=======\r?\n(?:[^\n]*\n)*?>>>>>>> `, which also accepts diff3 `|||||||` lines between the markers.
- The J1 check "a regex that does not compile at contract load" is in `codebase-rules` (`content_rules.rs`, CBK-0301): `codebase-contract` is pure and has no regex engine, and adding one would be a new dependency of that crate.
- A CRLF conflict fixture would be rewritten by `.gitattributes` (`eol=lf`), so the CRLF case is a unit test only.

## Tests changed after their commit

- `content_rules.rs`: the root-relative `paths` case expected a file outside the project to be reported; a project only looks at its own files, so the expected result is the project's file `/apps/web/src/**` matches. Fixed before any other commit; a test for a glob without a slash was added.
- `base_layer_update.rs`, `rust_layer_update.rs`: the version of the tree, 1.4.0 to 1.5.0, `RELEASE` to `v1.5.0`, and the 1.5.0 changelog assertion. `tests/expect/shop/*.json`: the rule counts 22 to 25 and 17 to 20.

## Not done

- No full workspace tests (the gate's). The J3 and J4 commits are in the reverse order of test first (the layer commit precedes the test commit that follows its version), because the tests of J4 only follow the tree.
- No reviewer, no PR (the caller opens it).

## CI fix (thread)

CI `check` failed in `update_shop`: the v2 change set of `tests/fixtures/update/shop-v2/` named base 1.5.0, which is now also the tree's version. The change set moves to base 1.6.0 (as MIS-0059 did for 1.5.0), with `tests/expect/update/shop-*.txt` (also 22 to 25 rules), `tests/golden/update/shop/GUIDE.md`, `docs/update.md` and `crates/codebase/tests/update_shop.rs` following. Tests: `update_shop`, `update_abort`, `update_handoff` pass.
