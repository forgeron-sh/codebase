# MIS-0036 report (coder)

Branch `claude/mis-0036-notebook-leftovers`, from the contract at 0ae7cea. No spike. Light lane (T1).

The harness refused the coder's writes of this file (Write tool and shell heredoc); the coder returned its text and the orchestrator committed it.

## What was built

**L1, one check for every loader.** The check of the workflow problems of the merged contract moved from `check.rs` to `crates/codebase/src/extends.rs`, into a new `extends::load(contract, text)`: it resolves the layers of `extends` (`resolve_with_fragments`, now private), prints a resolution failure as before (`fail`, exit 2), then calls `merged_workflows`, the MIS-0035 function moved as it was (`codebase_plan::workflow_errors` over the layers' fragments then `codebase.toml`, rendered with `Error::render`, `error: N problems` when several, exit 2). Both loaders call it right after their own parse: `check::load_contract_with_fragments` (`check`, `commit-msg`, `plan`, `run`) and `tool_common::load_contract` (`tool add`, `tool outdated`, `setup`/`install`, `exec`, `doctor`, and the tools step of `run`). No second implementation; `extends::resolve` (used only by `tool_common`) was removed. No change to the merge, no new network access, no new dependency. A contract with no merged workflow problem goes through the same calls as before: every existing test is unchanged and green. `docs/cli.md` lists the commands that refuse a merged workflow problem with exit 2, `commit-msg` included, and says that `check --contract` does not merge the layers; `docs/plan.md` says the same in its CBK-0539 paragraph.

**L2, exact step lines across layers.** `Sources::steps` (`crates/codebase-plan/src/sources.rs`) replays the merge of the texts' step lists with provenance (`replay`): while no text has given a non-empty list, the first that does gives it whole as written; each later text drops the entries starting with `!` and those its `"!x"` name, then appends each of its entries not starting with `!` and not listed yet; an empty or absent list changes nothing. That is `merge_arrays` and `merge_tables` of `codebase-contract`, including the round trip through `Contract` that drops an empty `steps`. When the replayed values equal the merged steps, each step gets the line of its own entry; otherwise the MIS-0035 search is kept as the fallback. The rule is in the doc comment of `steps`, with the NB-0056 layout as its example. Linear (membership in a set).

**L3, two tests that can fail.** In `crates/codebase-store/src/latest.rs`: the escaped-key case of `an_index_entry_keeps_only_the_string_under_its_key` holds a key written with a JSON escape beside a plainly written `version` entry that ranks lower, and expects the escaped entry's `3.0.0` with nothing skipped; a new test `the_index_reader_needs_serde_json_without_arbitrary_precision` holds `1e400` and `[-1e400]` passed over (not JSON), an entry `7` and an entry `1.5` (not an object), and numbers under the key (skipped and counted).

**L4.** `candidate` refuses a version whose build metadata is not semantic versioning's (`is_semver_build`: dot-separated, non-empty identifiers of `[0-9A-Za-z-]`); it is passed over like a pre-release. Pins and the lock rule are unchanged. `docs/tools.md` says so.

**L5.** `read_back_tag` in `crates/codebase-tools/src/parse.rs` takes the source and is called for `github-releases` too: two `{version}` is CBK-0434 with the `why` adapted. The schema expresses it only in the description of `tag`: the doc comment in `model.rs` says "exactly one `{version}`" and `schema/codebase-tool-manifest-1.json` was regenerated (`cargo run -p codebase-tools --example generate-tool-schema`), one line changed. New invalid fixture `tests/fixtures/tools/invalid/release-tag-two-versions.toml` with `tests/expect/tools/release-tag-two-versions.txt`.

Check of existing manifests: no manifest of `registry/tools/` (`node.toml`, `bun.toml`), `tests/fixtures/`, `examples/`, nor any manifest text in the Rust tests, has a `tag` with two `{version}` except the `git-tags` fixture `git-tag-two-versions.toml`, already invalid (29 `tag =` lines searched, and the `.rs` files).

**L6, docs only.** `docs/tools.md` (Licence) states that the rule of `AGENTS.md` covers the dependencies built into Codebase, not the tools a repository downloads and runs, and that a manifest's `licence` is the tool's own. `registry/tools/README.md` (Bun) says the binary links LGPL libraries, that Bun stays, and that this was the owner's delegated decision of 2026-12-01. `docs/exec.md` says that leaving `LOCALAPPDATA` out under `--strict` on Windows is a decision of 2026-12-01, not an oversight.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 L1 | `-p codebase --test tool_workflow`, `the_tool_commands_refuse_a_workflow_problem_of_the_merged_contract`: the `workflow-layered` fixture through `tool add acme@1.0.0`, `tool outdated`, `setup --frozen --offline`, `exec -- <codebase> --version`, `doctor` (with `CODEBASE_OFFLINE=1`): exit 2, CBK-0539 with `--> rules/flow/rule.toml:8 (layer path:layer)`, nothing on stdout, nothing in the home; `setup`'s stderr equal to `check`'s | pass; failed before at 86d5ee1 (`tool add` exit 1 with CBK-0505; `tool outdated`, `setup`, `exec`, `doctor` exit 0) |
| J1 valid contract | `the_tool_commands_accept_a_valid_merged_contract_with_a_workflow`; every existing `tool_cli`, `setup`, `exec`, `doctor`, `check_*`, `plan_cli`, `run_*` test unchanged | pass before and after |
| J2 L2 | `-p codebase-plan --test workflow`, `a_step_repeated_in_a_layer_and_in_a_later_layer_points_at_the_entry_it_comes_from` (real `merge`; layer one `["all", "all"]`, layer two `["x", "all"]`: CBK-0539 at `rules/one/rule.toml:5` and `:6`; layer two `["!all", "all"]`: one at `rules/two/rule.toml:6`) | pass; failed before at 838216c |
| J3 L4 | `latest::tests::build_metadata_outside_semver_is_not_a_candidate` (`2.0.0+a+b`, `+a_b`, `+a b`, `+é`, `v2.0.0+a+b` give `1.0.0`; same under `bun-v{version}`; `1.0.0+build.7`, `1.0.0+Build.07.x9Z` still candidates) | pass; failed before at 256e383 |
| J3 L5 | `-p codebase-tools --test manifest`, `the_tag_of_github_releases_has_one_version`, the new invalid fixture through the fixture tests | pass; failed before at 256e383 |
| J3 L6 | the docs | done |
| J4 L3 | the two mutations below | each test fails under its mutation |
| J4 the rest | fmt, clippy `-D warnings`, nextest 1173 passed / 9 skipped, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check` on the repository | pass locally; CI on the pull request |

## The two L3 mutations

Both in a copy of the branch outside the repository, with its own `CARGO_TARGET_DIR`, never committed.

1. Keys compared before their escapes are decoded (`KeySeed::visit_str` returned `false`, a new `visit_borrowed_str` compared): the escaped-key case fails (`("1.0.0", 1)` instead of `("3.0.0", 0)`). Under the same mutation the old case passed: it could not fail.
2. `arbitrary_precision` on for the workspace `serde_json`: `the_index_reader_needs_serde_json_without_arbitrary_precision` fails (`1e400` read; without the `1e400` cases, the entry `1.5` is read as an object). The existing `an_index_entry_keeps_only_the_string_under_its_key` also fails on its `1e400` case.

## Tests fixed after their commit

None. The L3, L4 and L5 tests share one tests commit (256e383); the L3 tests pin existing behaviour and pass on the old code, their proof is the mutations.

## Choices where the contract left room

- The shared check lives in `extends::load`, so that resolving the layers and checking the workflows are one step no loader can take apart.
- `tool check` does not exist (`tool` has `add` and `outdated`); the L1 tests use `tool add`, `tool outdated`, `setup --frozen --offline`, `exec` and `doctor`, all offline.
- L2 replays the merge rather than searching better; the search stays as a fallback.
- L5: only the `why` differs between the two sources.

## Findings

In NB-0057: no `tool check` command; `arbitrary_precision` was already pinned by an existing case; the stated reason of the manifest licence check in `docs/tools.md` points at a rule L6 narrowed; the build-metadata rule does not reach `latest` of `github-releases` (`version_of`); a `-` in build metadata is still read as a pre-release; when the `Sources::steps` fallback is reached.

## CI

CI runs on pull requests only; the orchestrator opens it. Status stays `running` until it is green on the three systems.
