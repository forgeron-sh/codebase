# MIS-0014 report

Written by the orchestrator from the coder's final message: the coder's session could not create this file (the Write tool refused it). Nothing below was re-verified by the orchestrator.

## Commits (from 0061a46)

- `b0a6e80` mission set to `running`.
- `d07e9dc` the tests of J1 (`crates/codebase/tests/check_update.rs`) and the expected files in `tests/expect/check-update/`.
- `cd9e545` the code, the schema `schema/codebase-check-update-1.json`, the generator example and the two schema tests.
- `dacb07e` mission set to `review`, with a Log entry.

## Results reported by the coder (Linux, `CARGO_TARGET_DIR=/tmp/target-mis-0014`)

- `cargo fmt --all`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: no warning.
- `cargo nextest run --workspace --locked`: 535 passed, 0 failed, 7 ignored (dependency-cruiser and gitleaks tests, tools absent). The 13 `check_update` tests pass.
- `xtask::j2` first failed twice because `cargo-nextest` and `cargo-deny` were not installed; installed under `/tmp/nextest-mis-0014`, cargo-deny 0.21.0 (0.22.1 needs rustc 1.95, the toolchain is 1.93). `cargo deny check bans` ok, with an "unmatched wrapper" warning the coder says is not theirs.

## What was built

`codebase check-update [--json]` reads `codebase.lock` only. For each layer, in lock order, it finds the latest version as `update` does, fetches it into a temporary directory removed at the end, and compares its tree with the locked tree.

- Release tags: the latest version is the highest tag `X.Y.Z` or `vX.Y.Z`, pre-releases ignored. `latest` is the `version` of `layer.toml` at that tag.
- Branch or no reference: the branch as it is now is compared.
- `path:` layer: the directory as it is now, compared with the lock's tree hash.

The pure module `check` of `codebase-update` holds the breaking rule, the text, the JSON, the schema and the exit code. `codebase-update` now depends on `schemars`, `serde` and `serde_json` (already in the workspace, same pinned versions); `Cargo.lock` gains three lines. Nothing is written: each test compares every file and `git status --porcelain` before and after, and a dirty tree is accepted.

## J1 lines and their tests

| J1 line | Test |
| --- | --- |
| tags up to v1.1.0: exit 10, `minor.txt` and `minor.json` | `a_minor_update_exits_10` |
| v2.0.0 added: exit 11, `breaking.*` | `a_breaking_update_exits_11` |
| tag `v2.1.0-rc.1` has no effect | `a_pre_release_tag_changes_nothing` |
| up to date: exit 0 and `Up to date.` | `a_repository_at_its_latest_exits_0` |
| changed `path:` layer: exit 10 | `a_changed_path_layer_exits_10` |
| lock missing or invalid: exit 2 with `CBK-0411` | `a_missing_lock_exits_2`, `an_invalid_lock_exits_2` |
| unreachable source: exit 4 naming it | `an_unreachable_source_exits_4_and_names_it` (text and JSON) |
| hashes and `git status --porcelain` unchanged | the `check` helper, used by every test |
| valid JSON; committed schema equals the generated one | `text_and_json`, `the_committed_schema_is_the_generated_one`, `the_schema_is_not_vacuous` |
| dirty tree accepted | `a_dirty_tree_is_fine` |

## Choices where the mission left room

- Fixtures: reuses `tests/fixtures/update/cli/` through `tests/support/update.rs`, not `tests/fixtures/update/policy/`: same three tags and two layers. At v2.0.0 `base` and `kit` are both 2.0.0, so `breaking.*` lists both.
- JSON `source` field: the lock's string, with its tag. Expected JSON files contain `<POLICY>` in place of the policy repository path, which changes on every run.
- Text word: `breaking`, `minor` (major or minor went up) or `patch`. The last covers a patch or a changed tree with no version change, which the mission does not provide for.
- JSON `breaking`: true only for a layer that is behind. An unreadable version is never declared breaking.
- Missing `path:` directory: exit 4, naming the source.
- Schema tests: the two schema-equality tests are in the code commit, since they call `codebase_update::check_update_schema`. The tests commit compiles on its own.

## What could not be done, or where the coder stopped

- Stop-when case: a layer locked on a commit (40 or 64 hex digits that is not a tag) has no latest version the tags can name. The coder did not block the mission: the command refuses with `CBK-0407` and exit code 1, naming the layer and the commit. The owner must confirm this refusal or say what to compare such a layer with. Recorded in the Log. A non-semver tag name such as `latest` is treated as a branch.
- macOS and Windows: not tested.
- Bug-fix check replay: none applies, it is a new feature.
