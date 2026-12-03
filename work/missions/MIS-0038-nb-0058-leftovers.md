+++
id = "MIS-0038"
title = "Leftovers of NB-0058: the licence check's own reason, build metadata in `latest` of GitHub releases, the empty branch of the step replay, a test that detects arbitrary_precision"
initiative = "INI-0003"
status = "done"
depends_on = []
decided = ["DEC-0004", "DEC-0039"]
touches = ["crates/codebase-tools/src/parse.rs", "crates/codebase-tools/src/licence.rs", "tests/expect/tools/agpl-licence.txt", "docs/tools.md", "registry/tools/README.md", "crates/codebase-store/src/latest.rs", "crates/codebase-store/src/releases.rs", "crates/codebase/tests/tool_cli.rs", "crates/codebase/tests/support/toolcli.rs", "docs/cli.md", "docs/store.md", "crates/codebase-plan/src/sources.rs", "crates/codebase-plan/tests/workflow.rs", "crates/codebase/src/extends.rs"]
risk = "T1"
needs_owner = []
+++

## Objective

Close NB-0058, the review leftovers of MIS-0036, with the five choices below (K1 to K5), made by the owner's delegation of 2026-12-03 ("the most conservative choice"): no behaviour that a user sees changes except that `latest` of a `github-releases` source now applies the build-metadata rule `json-index` and `git-tags` already apply. Everything else is a text, a test or a doc comment.

## Why

NB-0058 (and the overlapping points of NB-0057): the reason `docs/tools.md` and the diagnostic give for refusing a GPL, AGPL or LGPL tool points at a rule (`AGENTS.md`, DEC-0004) that MIS-0036 said does not reach tools; the build-metadata rule of MIS-0036 L4 is in `candidate` only, so `latest` of a `github-releases` source (read by `version_of`) does not apply it; the empty-list branch of `replay` is said to be unreachable; the test `the_index_reader_needs_serde_json_without_arbitrary_precision` holds cases that do not detect the feature; the doc comment of `extends::load` names `setup` without its alias `install`.

## Constraints

- **K1, the licence check gets its own reason; text only.** Decided (owner's delegation, 2026-12-03): the rule "no GPL, AGPL or LGPL" of `AGENTS.md` (DEC-0004, enforced by `cargo deny`) covers the dependencies built into Codebase, not the tools a repository downloads and runs. The manifest check that exists today stays exactly as it is: `licence::check` (`crates/codebase-tools/src/licence.rs`) and `Parser::licence` (`crates/codebase-tools/src/parse.rs`) refuse a tool whose own `licence` leaves only GPL, AGPL or LGPL choices, with CBK-0427; `A OR B` with one acceptable side still passes; Bun (`licence = "MIT"`) stays. What changes is the stated reason, which becomes a choice of the manifests of this registry, not the rule of `AGENTS.md`:
  - the `why` of CBK-0427 in `parse.rs` (today "no GPL, AGPL or LGPL tool is accepted, as no such dependency is in this repository") says that the manifests of this registry accept no tool whose own licence is GPL, AGPL or LGPL, a choice of the registry, distinct from the rule on the dependencies built into Codebase; `what`, `fix`, the code, the location and the exit code are unchanged; `tests/expect/tools/agpl-licence.txt` follows;
  - the module doc of `licence.rs` (today "the rule of the repository, `deny.toml`") gives the same reason;
  - `docs/tools.md`, section Licence: the first paragraph no longer says "as no such dependency is accepted in this repository"; it says the refusal is a choice of the registry's manifests, and the second paragraph (scope of the `AGENTS.md` rule, Bun) stays true next to it, so the two no longer pull in two directions. It names this decision (owner's delegation of 2026-12-03, MIS-0038). `registry/tools/README.md` changes only if a sentence of it gives the old reason.
  - The doc comment of `Manifest::licence` (`model.rs`) and the schema give no reason and do not change; the schema is not touched.
- **K2, one predicate for build metadata, applied to `github-releases` too.** The rule of MIS-0036 L4 (build metadata that is not semantic versioning's, dot-separated non-empty identifiers of `[0-9A-Za-z-]`, makes a version no candidate for `latest`) is one function in `codebase-store` (today `is_semver_build` in `latest.rs`, made `pub(crate)` or moved next to `is_plain_version` in `releases.rs`), called by `candidate` and by the reading of a `github-releases` tag: no second copy of the rule. For a `github-releases` source there is no other release to fall back on (the API names one), so a latest release whose version, read through the template, has such build metadata is refused the way a draft or a prerelease is (`tag_of`): `codes::NO_RELEASE` (CBK-0502), naming the repository and the tag (escaped by `escape_control`), why "`latest` is ... build metadata of semantic versioning" in the words of `docs/tools.md`, fix "pin an exact version". A kept answer (`latest_release_cached`) is read through the same rule: a kept tag the rule refuses is not used. `version_of`'s other uses, `is_plain_version`, the lock's rule of exact versions and an explicit pin are unchanged (a pin `2.0.0+a+b` still passes the rule of the lock). `docs/tools.md` (Which version is `latest`, the sentence on GitHub releases), `docs/cli.md` (the `github-releases` line of `latest`) and `docs/store.md` (The latest release) say it. Tests (fail before): through `codebase tool add acme@latest` with the releases API answering `v2.0.0+a+b` (`release_json` of `crates/codebase/tests/support/toolcli.rs`): CBK-0502 naming the tag, the exit code of a refused prerelease, `codebase.toml` and `codebase.lock` unchanged, no download asked; a unit test in `releases.rs` that a kept tag `v2.0.0+a+b` is not used; and still accepted: `v1.0.0+build.7` reads as `1.0.0+build.7` (unit level is enough).
- **K3, the empty branch of `replay`: kept and made testable.** The `list.is_empty()` branch of `replay` (`crates/codebase-plan/src/sources.rs`) is reached by valid texts: `Sources::steps` passes an empty slice for every text that does not state the workflow (`map_or(&[][..], ...)`), not only for `steps = []`, which `parse` refuses. It is not a no-op either: the first text that states the workflow is inserted whole by the merge (`merge_tables`, `None => over.clone()`), so a `!` entry it holds stays in the merged list while later texts do not state the workflow; without the branch, `replay` would drop it there (`retain`) and the layout would leave the replay for the fallback search. So the branch stays, and:
  - the doc comment of `replay` says that an empty slice stands for a text that does not state the workflow (or an empty list) and that such a text changes nothing, as the merge leaves an absent key alone;
  - a unit test in `sources.rs` compares `replay` with the real merge (`codebase_contract::merge` folded from `Contract::default()` as `extends.rs` does) on a layout where the branch decides, for example a first text `["!a", "b"]` followed by a text without the workflow: the values and (text, index) pairs are those of the merge. Show in the report that the test fails with the branch removed (a temporary mutation, not committed). If the real merge does not keep the `!` entry, stop (see Stop when): the analysis above is wrong and the choice goes back to the owner.
  - NB-0058's sentence "no valid text reaches it" is answered in the Log: wrong for an absent workflow, right for `steps = []`.
- **K4, the arbitrary_precision test keeps its name and only cases that detect the feature.** In `crates/codebase-store/src/latest.rs`, `the_index_reader_needs_serde_json_without_arbitrary_precision` keeps its name. Each case left in it fails when `serde_json` gets `features = ["std", "arbitrary_precision"]` in the workspace `Cargo.toml` (in a scratch copy outside the repository, not committed; the report lists every case with its result under the feature). NB-0057 says `1.5` as an entry and `1e400` detect it and `7` and the numbers under the key do not; check each, `[-1e400]` included. The cases that do not detect it leave this test: removed when the same behaviour is asserted by another test (name it in the report), else moved into `an_index_entry_keeps_only_the_string_under_its_key`, never dropped silently. Its doc comment states only what the remaining cases show. At least one case that is not the `1e400` of `an_index_entry_keeps_only_the_string_under_its_key` stays (the float entry), so the test is not a copy of the other.
- **K5, `install` in the doc comment of `extends::load`.** `crates/codebase/src/extends.rs`: the list of commands names `setup` and its alias `install`, as `docs/cli.md` does. Comment only.
- Out of scope, left in the notebook: a `-` in semantic-versioning build metadata (`1.0.0+build-1`) is still not a candidate (NB-0057); the fallback search of `Sources::steps` reached by the test helper `merged` of `crates/codebase-plan/tests/workflow.rs` (NB-0057); a `github-releases` latest release whose tag holds a pre-release (`v2.0.0-rc.1`) without the API's `prerelease` flag; dropping the licence check (the owner kept it).
- The rules of `AGENTS.md`; no new dependency (the workspace `Cargo.toml` and `Cargo.lock` unchanged); no `unsafe`, `unwrap`, `expect`, `panic` or indexing in library code. The CI portability lessons of MIS-0026 to MIS-0036 (gated items, temporary directories only, no real system path; the loopback guard `no_loopback()` of `tool_cli.rs`). `cargo fmt --all` before every push. CI runs only on pull requests: push, then say so; the orchestrator opens the PR.

## Spikes

None.

## Out of scope

See the list in Constraints. Any other source of versions, any change to the lock, to `is_plain_version` or to the manifest schema.

## Context

NB-0057, NB-0058; `work/runs/MIS-0036/review.md`; MIS-0036 (L4, L6 and its Log); DEC-0004 (the licence rule of the dependencies), DEC-0039 (the error standard); `crates/codebase-tools/src/licence.rs`, `parse.rs` (`Parser::licence`); `crates/codebase-store/src/latest.rs` (`candidate`, `is_semver_build`, the index tests), `releases.rs` (`latest_release`, `latest_release_cached`, `tag_of`, `version_of`); `crates/codebase/src/tool_common.rs` (where `latest_release` is called); `crates/codebase-plan/src/sources.rs` (`Sources::steps`, `replay`); `crates/codebase-contract/src/merge.rs` (`merge_tables`, `merge_arrays`); `crates/codebase/src/extends.rs` (`load`); `docs/tools.md` (Licence, Which version is `latest`), `docs/cli.md`, `docs/store.md`.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | the licence check states its own reason; behaviour unchanged | `tests/expect/tools/agpl-licence.txt` with the new `why`, committed first (fails before the `parse.rs` change); `grep -rn "no such dependency" crates docs registry tests` prints nothing; every existing fixture of `tests/fixtures/tools/` and `registry/tools/` keeps its verdict (existing tests unchanged and green); `docs/tools.md` Licence as K1 says |
| J2 | `latest` of `github-releases` applies the build-metadata rule through the one predicate | K2 tests, committed first (the `tool add` one and the kept-answer one fail before); `1.0.0+build.7` still read; one definition of the rule (`grep -rn "fn is_semver_build" crates` prints one line, or the moved function's name does); `docs/tools.md`, `docs/cli.md`, `docs/store.md` |
| J3 | the empty branch of `replay` is tested and documented | K3 unit test (equal to the real merge), its failure with the branch removed shown in the report; the doc comment of `replay` |
| J4 | the arbitrary_precision test detects the feature with every case | K4: the report's table of each case under the feature (scratch copy), every remaining case failing; the moved or removed cases named with the test that still asserts them |
| J5 | the doc comment of `extends::load`; nothing else changed | K5; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check` clean; CI green on the three systems |

## Stop when

- K1 would change which manifests are accepted (a fixture or a registry manifest changes verdict), or needs the schema to change.
- K2 needs `is_plain_version`, the lock's rule of exact versions or an explicit pin to change, or an existing test of `tool add`, `tool outdated` or `setup` to change its expected output for a tag without build metadata.
- K3: the real merge does not keep a `!` entry of the first text that states a workflow, or `replay` differs from the merge on a layout the test covers: the analysis of K3 does not hold and the choice goes back to the owner.
- K4: no case other than `1e400` fails under the feature (then say so in the Log and ask before deciding what the test keeps).

## Log

- 2026-12-03, orchestrator: contract written. The choices of K1 to K5 were the owner's delegation of 2026-12-03 ("the most conservative"). When the mission is done, the bookkeeping pull request sets NB-0058 to `fixed`; NB-0057 stays `open` for its two points left out of scope.
- 2026-12-03, coder: the first coder's run was ended by a container restart after the J5 commit; a second coder resumed on the same local branch, committed the pending test comment, ran the checks and the "fails before" runs, and wrote the report. No spike.
- 2026-12-03, coder, K3: NB-0058's sentence "no valid text reaches it" is wrong for a text that does not state the workflow (`Sources::steps` passes an empty slice for it, and the branch decides there: without it, a `!` entry of the first text that states the workflow is dropped, which the real merge keeps) and right for `steps = []`, which `parse` refuses. The real merge keeps the `!a` of `["!a", "b"]` under a later text without the workflow, so the analysis holds.
- 2026-12-03, coder, K4: under `arbitrary_precision` (scratch copy) `1e400`, `[-1e400]` and the entry `1.5` are accepted; the entry `7` and the numbers under the key give the same answer as without the feature. `7` left the test (the entry `2` of `an_index_entry_keeps_only_the_string_under_its_key` asserts it); the numbers under the key moved into that test. Details in `work/runs/MIS-0038/report.md`.
- 2026-12-03, reviewer (fresh, light lane, `work/runs/MIS-0038/review.md`): valid, no blocking finding. 20,037 hostile tags against `main` on three paths: 1,836 differences, all the intended refusals; the empty branch of `replay` decides the result in 8.4 % of 200,000 random layouts, so keeping it was right.
- 2026-12-03, orchestrator: done. CI green on Linux at b3742fc. NB-0058 fixed; candidates in NB-0059.
