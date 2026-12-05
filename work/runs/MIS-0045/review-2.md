# MIS-0045 review, round 2 (fresh reviewer, full lane)

Reviewed: 60b5d05 (fix round 1 on top of 325c172: ffe1a38, e6e7d42 for B1; 37cbb86, 2f062a0 for the `release_workflow` checker).

## Verdict: valid

No blocking finding. B1 of round 1 is fixed, re-verified with real binaries (old and new) on real repositories. The hardened checker reads block scalars the way YAML does; its rule that `publish` runs no repository code is still a denylist that ordinary edits can pass (notebook N1), as the coder says, and no milestone line depends on it.

## Command results

- **CI:** `ci` run 47453358377 on 60b5d05, `scope` verdict `full`. Job `check (ubuntu-24.04)` (145460607024) is green: Format, Clippy, Tests, "Codebase checks itself" (plain and strict) all succeed; nextest summary **1958 tests run, 1958 passed, 11 skipped** (round 1: 1953; the 5 new tests account for the difference). Every other job of the run is green (`check / never` skipped by design).
- **New tests, run locally by name on 60b5d05:**
  - `cargo test -p codebase --test replayable_source`: 6/6.
  - `cargo test -p xtask --test release_workflow`: 13/13.
- **The same tests on the code before the fix** (worktree at 325c172, own `CARGO_TARGET_DIR`):
  - `replayable_source` (file of ffe1a38, unchanged since): 4 passed, **2 failed**. The 2 failures are `update_of_a_repository_with_an_absolute_path_source_keeps_it_as_extends_names_it` (line 396) and `add_with_a_moved_absolute_path_source_keeps_it_as_extends_names_it` (line 376).
  - `release_workflow` at 37cbb86 (the tests before the checker fix): 10 passed, **3 failed**.
  - Both test commits compile on their own.
- **Scope:** 325c172..60b5d05 touches only these files, all inside `touches` or the run folder:
  - `crates/codebase/src/scaffold.rs`
  - `crates/codebase/tests/replayable_source.rs`
  - `xtask/tests/release_workflow.rs`
  - `work/runs/MIS-0045/fix-round-1.md`

  `update.rs` is not touched. No decision or mission contract is edited, and no dependency is added.
- **Assertions:** the test diffs remove nothing. `replayable_source.rs` only gains code (+101/-0). In `release_workflow.rs`, the removed lines of 2f062a0 are the old block-scalar reader and the module doc comment, not an assertion. No assertion was weakened.

## B1 re-verified, from my own code

Binaries: old = 91550a9, new = 60b5d05, pre-fix = 325c172, each built in its own `/tmp` worktree and target dir. For each scenario: the policy is a copy of the old tree's `layers/` and `shapes/`, then the old binary runs `new demo --policy path:<abs dir>`, then `git init` and commit, then old `check` (exit 0). Then the base `version` is bumped in the policy and the named binary runs.

| Scenario | `extends` = lock `source` after | `check` |
| --- | --- | --- |
| Original: `update --defaults`, new binary | yes, both still absolute | 0 |
| Same with the pre-fix binary (contrast) | no: lock `path:../../pol/...`, `extends` absolute | 2, CBK-0411 |
| `add crate foo --accept-moved-tag` (rust-workspace), new | yes, absolute | 0 |
| Same with pre-fix (contrast) | no: base relative, rust absolute | 2, CBK-0411 |
| Policy reached through a symlink (`path:<dir>/lnk`, old `new`), then `update` | yes, the symlink spelling is kept | 0 |
| Relative `extends` written by the new `new` (`path:../pol`), then `add --accept-moved-tag`, then `update` | yes, `path:../../pol/...` | 0 |
| The repository and the policy then moved together, bump, `update` | yes, relative | 0 |
| Two layers from two directories with odd spellings (`path:../../pol/./layers/base`, absolute `path:<pol2>/layers/rust/` with a trailing `/`), locked by the old `lock`, both bumped, `update`, then `add --accept-moved-tag` | yes, both spellings kept verbatim | 0 |
| Repository moved after creation, absolute policy left in place, `update` | yes, absolute | 0 |
| `update` run from a subdirectory | refused: CBK-0401 `cannot read codebase.toml`, nothing written | n/a |

Replacing the policy with the whole new tree (base 1.2.0 to 1.3.0, a new question `codebase_install`) makes `update` fail with CBK-0403 before it writes anything. That is round 1's N4, which predates this mission (DEC-0050). It is not B1.

## The `release_workflow` checker under attack

I compiled the checker unchanged in a scratch crate in `/tmp` and ran it on edited copies of `release.yml`, with PyYAML 6.0.3 as the oracle.

- **Block scalars.** `|-`, `|+`, `|2`, `|2-`, `|-2` and `|1` each hide a `persist-credentials: false` from YAML, and the checker flags every one. Headers that PyYAML rejects (`|0`, `|-0`, `|+-`, `|22`) give 0 problems, but GitHub cannot load such a file anyway.
- **Keys after a block.** A key after an empty `|-` (empty lines, or whitespace-only lines) is read by both. A `- run: |2` / `|1` on a dash line is flagged, and PyYAML agrees that the next line is content.
- **Other hiding tricks, all flagged or rejected by YAML:** a duplicate key; a multi-line quoted scalar; a multi-line plain scalar; `true #@`; a `permissions:` after a block.
- **Permissions, token and secrets: all flagged.**
  - Permissions: `write-all` on the job; `id-token: write` in `build`; a quoted `"actions": write` at the top.
  - Token: `GH_TOKEN` in a second publish step; the token in job-level `env`; `toJSON(github)`; `github['token']`; `github.token` in a `run`; the token as a `with:` input.
- **Unpinned actions: all flagged.** A tag; upper-case hex; a local `./` action; `docker://`; a tag with the sha as a comment. `owner/repo/path@<40 hex>` passes, by design.
- **`publish` running code.** Flagged: `env sh`, `xargs bash`, `command bash`, `busybox sh`, `$G api` and `gh release create … && gh api`. These edits **pass with 0 problems**:
  - `"dist/$ASSET" --version`, or `chmod +x dist/$ASSET && dist/$ASSET check`: the binary built from the tree.
  - `/usr/bin/git clone … && /bin/bash r/script.sh`.
  - `perl -e`, `ruby`, `pwsh`, `awk 'BEGIN{system()}'`, `find -exec`, `. dist/x`.
  - A step with `shell: python {0}`.

  The round-1 checker missed all of these too. The committed file does none of them. No milestone line depends on the rule: Objective 3 asks for a documented release, and the committed `release.yml` is correct. Notebook N1.

## Milestones

| Line | Covering check | Holds |
| --- | --- | --- |
| Obj. 1 / Acc. 3: `path:` note, relative source, kept consistent | `replayable_source` (6), including the 2 new tests for absolute sources under `update` and `add`; scenarios above | Yes (B1 fixed) |
| Acc. 1: `gh:` replays on a fresh clone | `replayable_source::a_gh_policy_is_recorded_as_is_and_a_fresh_clone_checks_from_it` | Yes (real GitHub: post-merge step) |
| Obj. 2: install step, `codebase_install` | `ci_install`, golden `check-from-release.yml`, `check_workflow`, `base_layer_update` (unchanged since round 1, green in CI) | Yes |
| Acc. 2: actionlint, runner install | actionlint by hand (report). The runner half is a post-merge step. | Partly (post-merge, as in round 1) |
| Obj. 3: release workflow and docs | `xtask/tests/release_workflow.rs` (13), `ci_install::run::the_files_of_the_release_workflow_are_installed`, `docs/release.md` | Yes |

## Notebook candidates

- **N1.** `xtask/tests/release_workflow.rs:326-347` (`foreign_code`), with no check on a step's `shell:`. `publish` can still run the downloaded binary (`"dist/$ASSET" --version`, an ordinary-looking sanity check, in the step that holds `GH_TOKEN`), `/usr/bin/git`, `/bin/bash`, `perl`, `ruby`, `pwsh`, `awk system()`, `find -exec`, `. file`, or a `shell: python {0}` step. `docs/release.md:23` ("runs no code of the repository") rests on human review. An allowlist of the commands of `publish` (`set`, `cd`, `ls`, `find -printf`, `grep`, `sha256sum`, `gh release create`) and of `shell: bash` would close it.
- **N2.** `xtask/tests/release_workflow.rs:9`: one line of the module doc runs past 100 columns (rustfmt leaves comments alone).
- **N3.** Round 1's N1 and N3 to N6 are unchanged by this fix round and still stand.
