# Review of MIS-0014 (`codebase check-update`), light lane (T1)

Filed by the orchestrator from the reviewer's final message (the reviewer's session cannot write report files). Reviewed at detached `aede23a`, own worktree, `CARGO_TARGET_DIR=/tmp/target-review-0014`.

## Verdict: valid

J1 holds. No finding breaks a milestone line or an `AGENTS.md` rule. One decision belongs to the owner before merge: the Stop-when case, below.

## Commands (Linux only; macOS and Windows not run)

- `cargo fmt --check`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0, no warning.
- `cargo nextest run --workspace --locked`: 535 run, 535 passed, 7 skipped (dependency-cruiser and gitleaks tests, tools absent). The first run gave 2 failures (`xtask::j2` `cargo_deny_check_passes` and `lint_selftest_passes`) because `cargo-deny` was missing; with cargo-deny 0.21.0 installed outside the repo, both passed. `cargo deny check bans` was not run as a separate command.
- `cargo nextest run -p codebase --test check_update`: 13 of 13 passed.

## Milestone table

| Part of J1 | Covering check (read, not only run) |
| --- | --- |
| exit 10, text and JSON of `minor.*` | `a_minor_update_exits_10`, via `text_and_json`: exact text and JSON files, one line ending in a newline, validated against the schema |
| exit 11, `breaking.*` | `a_breaking_update_exits_11`, same helper |
| tag `v2.1.0-rc.1` changes nothing | `a_pre_release_tag_changes_nothing`: still expects exit 10 and `minor.*`, so it can fail |
| up to date: exit 0, `Up to date.` | `a_repository_at_its_latest_exits_0`, with `current.txt` and `current.json` |
| `path:` layer changed gives exit 10 | `a_changed_path_layer_exits_10`: exit 0 first, then 10, per-layer `behind`, schema check |
| missing lock gives exit 2 with `CBK-0411` | `a_missing_lock_exits_2`; `an_invalid_lock_exits_2` covers `version = 9` |
| unreachable source gives exit 4, naming it | `an_unreachable_source_exits_4_and_names_it`: text and `--json`, policy path in stderr, empty stdout |
| hashes and `git status --porcelain` unchanged | the `check` helper wraps every test: a snapshot of every file plus `git status --porcelain --untracked-files=all` before and after |
| committed schema equals the generated one | `the_committed_schema_is_the_generated_one`, byte for byte (CRLF normalised) |
| JSON validates against the schema | `text_and_json`, plus `the_schema_is_not_vacuous` (unknown keys, a wrong schema name and a non-boolean flag are rejected) |

No line lacks a check and no check is vacuous. `a_dirty_tree_is_fine` covers the dirty-tree constraint.

## What the reviewer tried to break

Scratch code outside the repository; a policy at 0.1.0, then tagged v0.2.0 (`base` 0.2.0) and v0.2.1 (`kit` 0.1.1).

- 0.x breaking rule through the real binary (only unit-tested by the coder): `base 0.1.0 → 0.2.0 available (breaking).` and `kit 0.1.0 → 0.1.1 available (patch).`, exit 11; JSON in the documented key order; `git status --porcelain` empty after the run.
- Nothing written, temporary directory removed: with `TMPDIR` on a fresh empty directory, it was empty afterwards.
- `git` missing (`PATH=/nonexistent`): exit 4, "`git` is not installed", naming the source.
- Missing `path:` directory: exit 4, naming the layer and the path.
- Locked at a branch (`@main`): compared with the branch tip, exit 11.
- Locked at a tag that no longer exists (`@v0.0.9`): treated as a release tag, the latest tag is still reported.
- Locked at a commit: exit 1, `CBK-0407`, naming the layer and the commit; nothing else printed.
- Invalid source string in the lock (`ftp:nope`): exit 2 but with `CBK-0407`, not `CBK-0411` (finding 1).
- Locked at a tag in a repository that now has no release tag: exit 1, `CBK-0407` (finding 2).

## Process checks

- Tests `d07e9dc` before code `cd9e545`. The diff of `check_update.rs` between them adds 32 lines (the two schema tests) and removes or changes none: no assertion weakened or skipped.
- Touched files are inside `touches` (`crates/codebase/`, `crates/codebase-update/`, `schema/`, `tests/expect/check-update/`), except `Cargo.lock` (+3 lines, the consequence of the new dependencies) and the process files under `work/`.
- Mission contract: only `status` (ready to review) and a Log entry changed. No decision edited.
- Dependencies: `codebase-update` gains `schemars`, `serde` and `serde_json`, already pinned workspace dependencies; `cargo deny` passes.
- `examples/` untouched, no secret in the diff, no `unwrap`, `expect`, `panic` or indexing in the added library code (`unwrap_or_default` and `unwrap_or("")` are allowed).

## The explicit question: `CBK-0407`, exit 1, for a layer locked at a commit

The contract does not cover this case and does not forbid the coder's choice. Its Stop-when says: "The latest version cannot be told from tags for a source form the lock allows (for example a `gh:` reference to a commit): record it and ask." The coder refused instead of guessing, recorded it in the Log, and asked. But `AGENTS.md` says a mission whose contract looks wrong is set `blocked`, and the coder set it to `review`. Exit 1 is not in the mission's list (0, 10, 11, 2, 4) but the list does not say "only these", and 1 is the project's "anything else". No J1 line is affected; the extra test `a_layer_locked_at_a_commit_is_refused_not_guessed` only pins the refusal.

The owner has to confirm it, or say what to compare such a layer with, before the mission is `done`. The reviewer does not block. Caveat: one commit-locked layer makes the whole command fail with exit 1, with no report for the other layers, and a CI policy cannot tell this from a crash. A softer option is `latest = current` with `behind` computed on the tree; the owner chooses.

## Findings (none block)

1. A lock whose source string is invalid gives exit 2 with `CBK-0407`, not `CBK-0411` (`crates/codebase/src/check_update.rs`, the `LayerSource::parse(...).map_err(|e| Failure::from(e).invalid())` line in `check`). The mission says exit 2 with `CBK-0411` when the lock is "missing or invalid"; no J1 test covers it. Wrap the error as `CBK-0411` or record that `CBK-0407` is intended.
2. A source locked at a release tag, whose repository now has no release tag, exits 1 with `CBK-0407` (`latest_tag` error propagated by `?`). Consistent with the commit case, also outside the mission's exit codes, untested.
3. A `path:` layer changed with the same version prints `base 1.0.0 → 1.0.0 available (patch).` (`crates/codebase-update/src/check.rs`, `UpdateKind::Patch`). It reads oddly; the coder documented it and a test pins it; the mission gives no wording.
4. JSON `breaking` is false for a layer whose version cannot be read (`update_kind` returns `Minor`). It can hide a major bump written as something like `v2`. Documented and unit-tested; low risk.
5. Cases that work but have no test: the 0.x rule through the binary, the branch lock, `git` missing, an invalid source.

## Not re-verified

- macOS and Windows: not run by the coder or the reviewer.
- The `cargo deny check bans` "unmatched wrapper" warning the coder called not theirs: the reviewer saw only the `xtask::j2` test pass.
- The coder's counts (535 passed, 7 ignored, 13 `check_update` tests): reproduced exactly.
- `report.md` was written by the orchestrator from the coder's message; its claims match the diff and the Log, with no contradiction found.

## Notebook candidates

- A `path:` source that does not exist is mapped to exit 4 through a `GitError` of kind `Failed`, a type that says "git" for a case that is not git. A neutral `Unreachable` failure would be cleaner (`crates/codebase/src/check_update.rs`, `unreachable_source`).
- `Failure::report` always prints "check the source, your network and your git credentials", even for a missing local directory.
- Decide a project-wide rule for exit 1 versus exit 2 when a lock is readable but one of its entries is unusable (invalid source, commit, no tag).
- `update` and `check-update` share the latest-tag selection (`is_release_tag`, `latest_tag`). A future fleet use (INI-0009) will want a per-layer error in the JSON rather than a global exit 1.
- The `/tmp/codebase-fetch-*` and `codebase-j-update-*` directories left over by other test suites suggest a cleanup check in those tests.
