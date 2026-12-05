+++
id = "MIS-0091"
title = "The base layer forbids large files, conflict markers and private keys, through two new level 1 primitives, `max_size` and `forbids_content`"
initiative = "INI-0013"
status = "review"
depends_on = []
decided = ["DEC-0009", "DEC-0017", "DEC-0039", "DEC-0065", "DEC-0067"]
touches = ["codebase.toml", "crates/codebase-contract/src/", "crates/codebase-contract/tests/", "crates/codebase-rules/", "crates/codebase/tests/", "schema/codebase-1.json", "layers/base/", "codebase.lock", "examples/", "tests/expect/", "docs/rules.md", "design/17-git-hooks-and-secrets.md", "work/initiatives/INI-0013-git-hooks-and-repository-hygiene.md", "work/notebook/", "work/runs/MIS-0091/", "work/flow-log.md"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase check` (and so a hook, `check --staged`) reports a tracked file over a size, a file with a merge conflict marker and a file with a private key header, as three rules of the base layer, each with a fix text, a fixture, and a warning that becomes an error on 2027-03-01 like the other base rules.

## Why

`design/17` section 8: the checks of the `pre-commit-hooks` repository are mostly checks of the model, and are what replaces that tool in a hook. Two need a primitive the L1 rules lack: a size, and a pattern that may match anywhere in a file (`file_matches` is anchored from the first to the last character). This mission is independent of the dispatcher (MIS-0090) and of the engine model (INI-0015): it adds rules to `check`, which hooks and CI already run. The rest of section 8 (case collisions, escaping symlinks, executable bit, `protect-branch`, `signed-off`) is a later mission.

## Constraints

- `max_size = { bytes = N, paths = [globs]? }`: a file of the selected projects over N bytes is a finding; `paths` narrows it. `forbids_content = { regex = "...", paths = [globs]?, per = "file" }`: a file whose text contains a match anywhere (not anchored; multiline mode off by default, `(?m)` allowed) is a finding naming the first line. Binary files (a NUL byte in the first 8 KiB) are skipped by `forbids_content`, and a file that is not valid UTF-8 is read as bytes and matched as such. Both follow the primitives of MIS-0003: paths relative to the project, `/x` relative to the root, a pattern that does not compile is exit 2, the finding carries the 1-based line, never the matched text of a private key (the line number and the rule only).
- The rules, in `layers/base/rules/`: `max-file-size` (500 KiB = 512000 bytes, ignoring `**/*.lock`, `**/package-lock.json`, `**/pnpm-lock.yaml`, `**/Cargo.lock` and `**/*.snap`), `no-conflict-markers` (a line that starts with `<<<<<<< `, `=======` alone, or `>>>>>>> `, matched together as a conflict block, not a lone `=======` which is also a Markdown and RST heading underline), `no-private-key` (`-----BEGIN (RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY( BLOCK)?-----`). Each is `severity = "warning"`, `becomes_error = "2027-03-01"`, `for = "*"`, with `message`, `fix` and fixtures `pass/`, `fail/`, `expect.toml` run by the rule self-test (MIS-0003 layout). The fixtures hold only fake keys that are headers with no key material.
- The layer `base` gets version 1.5.0 and a `CHANGELOG.md` entry; no migration is needed (new rules). `codebase.lock` of the root and every `examples/` output that changes are regenerated (`cargo xtask shop`, committed), and `cargo xtask shop --check` is clean. The new rules do not make this repository's own `codebase check` fail: a file of the repository that matches is a finding to fix or a fixture that the contract's `fixture` kind already scopes out.
- The JSON Schema and `docs/rules.md` (create it if absent; look for the page that lists the primitives first) document the two primitives, each with an example and the codes. Codes continue the `03nn` range of `crates/codebase-rules/src/codes.rs`, each once.
- Library rules of `AGENTS.md`; no new dependency (`regex` is in).

## Out of scope

Case-insensitive collisions, symlinks that leave the repository, the executable bit, `protect-branch`, `signed-off`, an autofix, a size per kind, secret scanning (MIS-0096), reading the git history.

## Context

`design/17` section 8; MIS-0003 (the primitives and the self-test layout, interpretation list), `crates/codebase-rules/src/content.rs` and `selftest.rs`, `crates/codebase-contract/src/schema.rs` (`Rule`, `FileMatches`), `layers/base/rules/no-env-files/`, `docs/examples.md`, `docs/cli.md` (`check --staged`).

## Spikes

None.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the two primitives parse and are in the schema | `cargo nextest run -p codebase-contract --test json_schema --test rules_primitives` (the second is new: valid and invalid forms, an unknown key, a regex that does not compile at contract load; the first checks the committed schema is in step) |
| J2 | the primitives evaluate | `cargo nextest run -p codebase-rules`: a file over and at the limit; `paths` narrowing; a match on the first, a middle and the last line; a file with no match; a binary file skipped; a non-UTF-8 file matched; the finding line is 1-based and carries no matched text |
| J3 | the three rules of the base layer | `cargo run -p codebase -- rules test --skip-missing-tools layers/base/rules` and `cargo nextest run -p codebase --test rules_selftest` are green with each rule's pass and fail fixtures, including the Markdown heading underline that is not a conflict |
| J4 | the layer and the examples are in step | `cargo nextest run -p codebase --test base_layer_update --test dogfood`, `cargo xtask shop --check` clean, `codebase check --strict` on this repository exits 0 |

## Stop when

- A rule fires on a file of this repository that is not a fixture and cannot be fixed in the mission's `touches`: record the file and the rule, stop (do not widen the contract or weaken the rule).
- `cargo xtask shop` changes an example in a way that is not the version line and the new rules' lines: record the diff, stop.

## Log

- 2026-12-05, coder: J1, J2 and J3 pass; J4 is blocked on its last line, `codebase check --strict` on this repository exits 1 with 15 warnings from the new rules. Stop condition 1. The files: `tests/fixtures/merge/*/markers` (10 files) and `tests/expect/update/conflict-markers.md`, by `no-conflict-markers` (test data of the merge and update tests, which hold conflict blocks on purpose and cannot change); `layers/base/rules/max-file-size/fail/big.txt`, `layers/base/rules/no-conflict-markers/fail/notes.txt`, `layers/base/rules/no-private-key/fail/id_rsa` and `deploy.pem`, by the three rules (the fail fixtures of the rules themselves). The contract's `fixture` kind does not scope them out: a rule with `for = "*"` selects the fixture projects of `layers/**` as well, and `tests/fixtures/merge/**` is no project, so its files belong to the root project of kind `repository`. The existing `no-env-files` is overridden in `codebase.toml` for this reason. The way out needs `codebase.toml`, which is not in `touches`: an override of the three ids with `paths` that leave out `tests/fixtures/**`, `tests/expect/**` and `layers/**` (details in `work/runs/MIS-0091/report.md`). Not done: the contract, the rules and `codebase.toml` are untouched. Everything else is committed on the branch.

- 2026-12-05, owner (Ely, decision card): `codebase.toml` added to `touches`. Fix: the three rules are overridden in `codebase.toml` with `for = "!kind:fixture"` and `paths` leaving out `tests/fixtures/**`, `tests/expect/**` and `layers/**`; `codebase check --strict` on this repository exits 0. The layer's rules are unchanged.
