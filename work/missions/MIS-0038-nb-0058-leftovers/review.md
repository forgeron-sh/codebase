# MIS-0038 review (reviewer, light lane)

**Verdict: valid.** No blocking finding. Reviewed sha `66dca98` (coder commits `5165548..20bb552`).

## Commands (Linux, local, `CARGO_TARGET_DIR` in the session scratchpad, removed after)

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked` | 1198 passed, 9 skipped (the coder's 1176 predate MIS-0037's tests on this branch) |
| new tests by name | all pass at `66dca98` |

CI on the three systems: not run here, the orchestrator's (the branch has since moved to `a18f8c0`, Linux-only CI).

## Fails before (each in its own scratch worktree and its **own** target dir)

| Test | Commit (test only) | Result |
| --- | --- | --- |
| `codebase-tools::manifest the_rendered_diagnostics_are_the_committed_ones` | `5165548` | FAIL: rendered `why` is the old "no such dependency" text |
| `releases::tests::a_kept_tag_with_build_metadata_outside_semver_is_not_used` | `28c3189` | FAIL: `left: None, right: Some("CBK-0457")` (kept tag used) |
| `tool_cli a_latest_release_with_build_metadata_outside_semver_is_refused_as_a_prerelease_is` | `28c3189` | FAIL: `latest-build` went on to download `.../v2.0.0+a+b/...` (CBK-0461) |
| `sources::tests::a_text_without_the_workflow_changes_nothing_as_in_the_real_merge` | K3 mutation | see below (passes at `01c9f1b`, as expected: J3's fix is doc only) |

Caution for later reviews: a first J1 run sharing one `CARGO_TARGET_DIR` with the main checkout *passed* at `5165548`. Cargo hashes a workspace member's path relative to the workspace root and its dep-info lists the main checkout's absolute paths, so the worktree reused the HEAD binary (and `env!("CARGO_MANIFEST_DIR")` of the main checkout). A "fails before" run needs a target dir per worktree.

## Milestones

| Id | Covering check | Holds |
| --- | --- | --- |
| J1 | `the_rendered_diagnostics_are_the_committed_ones` on `tests/expect/tools/agpl-licence.txt` (fails before); `grep -rn "no such dependency" crates docs registry tests` prints nothing; fixture/registry verdict tests unchanged and green; `docs/tools.md` Licence | yes |
| J2 | the two K2 tests (fail before); `grep -rn "fn is_semver_build" crates` prints one line (`releases.rs:70`); `1.0.0+build.7` asserted in the kept-tag test; the three docs | yes |
| J3 | `a_text_without_the_workflow_changes_nothing_as_in_the_real_merge` (compares with `codebase_model::contract::merge`); fails with the branch removed; doc comment of `replay` | yes |
| J4 | `the_index_reader_needs_serde_json_without_arbitrary_precision` keeps `1e400`, `[-1e400]`, entry `1.5`, each reproduced failing under the feature | yes |
| J5 | doc comment of `extends::load`; fmt, clippy, nextest above; deny, lint-selftest, `shop --check` per the coder (no `Cargo.*` or `examples/` change); CI: orchestrator | yes, CI pending |

## What I tried to break

**1. `latest` of `github-releases` (differential with `main`).** An external harness (outside the repository, a fake `Transport`) built once against `main` (`70782a2`) and once against `66dca98`. It ran 20,037 tags (33 hand-picked hostile ones: `+`, `+.`, `+.a`, `++`, `+a..b`, `+a_b`, `+é`, `+٣`, fullwidth, zero-width, ESC, NUL, newline, `\`, `/`, `%2e`, a 100,000-byte build, 50,000 identifiers, 10,000 `+`, a 5,000-digit major; plus 20,000 random ones) × 5 templates. For each it ran `latest_release`, `latest_release_cached` offline on a kept tag written by hand, and `latest_release_cached` online. Out of 300,555 results, 1,836 differ. Each one is `ok V` on `main` and CBK-0502 (or, offline from the cache, CBK-0457) on HEAD, where `V` has build metadata outside semver: a refusal the mission meant. No valid tag is newly refused: `+build.7`, `+build-1`, `+0123`, `+-`, `-rc.1+b` and the 100,000 `a` all keep the answer `main` gives. `+.`, `+a..b`, `+a.` and every non-ASCII or control build were already CBK-0501 on both (`is_plain_version`). A refused tag is never kept (`keep` runs after `Ok`).

**2. K3, the kept branch of `replay`.** A scratch test drew 200,000 random layouts: 1 to 6 texts, each either with no `ci`, with another workflow, with an empty `[workflows.ci]`, or with 1 to 5 entries from `a b c !a !b !c !z`. On every one of them, the values of `replay` equal the real merge folded from `Contract::default()`, with no layout skipped. In 16,818 of them (8.4 %), the replay without the branch gives another answer. So the coder's argument holds: the branch is reached by valid texts and it decides. A real merge that empties the list also behaves as `replay` does: `skip_serializing_if = "Vec::is_empty"` removes the key, so the next list is inserted whole.

**3. Mutations K3 and K4, reproduced.** With the branch removed, `codebase-plan` gives 32 tests, 2 failed: the J3 test and my scratch random test, and nothing else. With `serde_json` `features = ["std", "arbitrary_precision"]`, `1e400` and `[-1e400]` become `ok 1.0.0`, and entry `1.5` becomes `ok 1.0.0 skipped 1`. Entry `7` (CBK-0501 "not an object") and the numbers under the key (`ok 1.0.0 skipped 2`) give the same answer with and without the feature. The report's table is confirmed.

## Process checks

Every test was committed before its code (J1, J2, J3). One test was changed after its commit: `0f56d4d` touched `a_latest_release_with_build_metadata_outside_semver_is_refused_as_a_prerelease_is`, in its doc comment only (`CBK-0502` became `NO_RELEASE`), and no assertion moved. Every touched file is in `touches`, apart from the mission's own status and Log. No decision was edited and no dependency was added. `examples/` is unchanged and the diff holds no secret. `docs/tools.md`, `docs/cli.md` and `docs/store.md` agree with the code. The Licence section no longer conflicts with `AGENTS.md`.

## Notebook candidates

- `crates/codebase-store/src/releases.rs` `latest_release_cached` rustdoc ("A kept answer that cannot be read, or one dated in the future, is asked for again") does not name the build-metadata case. The inline comment and `docs/store.md` do.
- `docs/cli.md:62` (`tool outdated`) says "Offline, a kept answer is used". For `github-releases`, a kept tag with build metadata outside semver is now not used, and the result is CBK-0457. No `tool outdated` test covers the new refusal.
- `github-releases` and `candidate` now disagree on `-`: `v1.0.0+build-1` is accepted from the releases API but is not a candidate for `json-index` or `git-tags` (`version.contains('-')`). NB-0057 already lists this, and the asymmetry is new.
- `is_plain_version` lets odd tags through as `latest` of `github-releases`: `0.0.1.+-`, `0.0.19build1+9`, `01.0.0+a`, `1.2+x`. This behaviour predates the mission and was out of scope.
- The report's row for `0f56d4d` should name the test that was edited after its commit (comment only).
- Process: "fails before" runs need a target dir per worktree (see above).
