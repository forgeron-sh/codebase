# MIS-0038 report (coder)

Condensed by the orchestrator from the coder's reply: the harness refuses subagents the write of this file. A container restart ended the first coder after its J5 commit; a second coder resumed on the same branch, committed the change left over, ran the full checks, the "fails before" runs and the K3 and K4 mutations. Nothing was pushed by the coders, so CI has not run on this mission yet. Light lane (T1), no spike.

## Commits

| Commit | Content |
| --- | --- |
| 5165548, 06800ff | J1 test, then fix: the licence refusal (CBK-0427) states its own reason, a choice of the registry, in `parse.rs`, `licence.rs`, `tests/expect/tools/agpl-licence.txt`, `docs/tools.md`. No verdict changed |
| 28c3189, 6383df6 | J2 tests, then fix: one predicate `is_semver_build` (moved to `releases.rs`, `pub(crate)`) used by `candidate`, `latest_release` and `latest_release_cached`; a `github-releases` latest tag with build metadata outside semver is refused with CBK-0502 ("pin an exact version"); `v1.0.0+build.7` still accepted |
| 01c9f1b, 2f6a839 | J3 test, then doc comments: the empty branch of `replay` is kept and tested against the real merge (`codebase_model::contract::merge`), because valid contracts reach it |
| fbd284a | J4: `the_index_reader_needs_serde_json_without_arbitrary_precision` keeps its name and the three cases that detect the feature (`1e400`, `[-1e400]`, the entry `1.5`); the cases `7` and the numbers under the key moved to `an_index_entry_keeps_only_the_string_under_its_key` |
| f6e26f2 | J5: the doc comment of `extends::load` names `install` |
| 0f56d4d, 64104c5, 20bb552 | the test comment left uncommitted, a rustdoc fix, status `review` and the Log |

## Results (Linux, local)

fmt, clippy `-D warnings`, nextest (1176 passed, 9 skipped), `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, rustdoc `-D warnings` on two crates: all pass.

Fail before: J1 `the_rendered_diagnostics_are_the_committed_ones` at 5165548; both J2 tests at 28c3189.

K3 mutation (the empty branch removed): only `a_text_without_the_workflow_changes_nothing_as_in_the_real_merge` fails. The real merge keeps the `!a` entry, so NB-0058's suggestion to remove the branch was wrong.

K4 mutation (`arbitrary_precision` on in a scratch copy): `1e400`, `[-1e400]` and the entry `1.5` fail, so they stay; `7` and the numbers under the key do not detect the feature.

## Not done

CI on the three systems. The first run left a scratch worktree `ap` and its target in the session scratchpad that the harness would not remove.
