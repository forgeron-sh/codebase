# MIS-0045 review, round 1 (reviewer, full lane)

Reviewed: d71db0b (code). The head 1c9628b only adds MIS-0057 bookkeeping in `work/` and was ignored.

## Verdict: not valid

One blocking finding.

### B1. `update` and `add` write a relative lock source that no longer matches `extends`, so the repository stops conforming (CBK-0411)

- **Where:** `crates/codebase/src/scaffold.rs:215-221` (`locked`, which goes through `recorded_source` at 238-246). It is called from `crates/codebase/src/update.rs:905` and `crates/codebase/src/scaffold.rs:582` (`add` with a moved layer). `update` and `add` rewrite the lock entry's `source` to the new relative form, but they leave the `extends` entry of `codebase.toml` as it is. `check` matches the two strings exactly.
- **Reproduced:** a repository made by the old binary (91550a9) with `--policy path:/tmp/rv45/p7` has an absolute `path:` in both `extends` and the lock, and `codebase check` passes. I bumped the policy's base version and ran the new binary's `codebase update --defaults`. Afterwards `extends` is still `path:/tmp/rv45/p7/layers/base` while the lock says `path:../../p7/layers/base`, and `codebase check` exits 2 with `CBK-0411 the layer path:/tmp/rv45/p7/layers/base is not in codebase.lock`.
- **`add` does the same:** `codebase add crate foo --accept-moved-tag` after a change of the policy directory gives the same CBK-0411. With the old binary, both `update` and `add` keep the two strings equal and `check` stays conform. Running `codebase lock` repairs the repository (it goes back to absolute).
- **Why it blocks:** it makes Objective 1 false. `codebase.toml` and `codebase.lock` no longer record the same source, and `update`/`add` regress on every repository made from a `path:` policy before this version. That includes the 2026-12-03 hand test this mission comes from.
- **Not caught by the tests:** `update_keeps_a_relative_path_source_relative` only covers a repository whose `extends` is already in the relative form.
- **Possible fixes:** keep `entry.source` when it names the same directory, or rewrite `extends` together with the lock.

## Command results

- **CI:** run 47450980163 on d71db0b is a reduced run. Its `scope` job cites full run 47449445594 on 952c316 (the only change since is `work/runs/MIS-0045/report.md`). In that full run, job `check (ubuntu-24.04)` (145447393552) is green: 1953 tests run, 1953 passed, 11 skipped. Every other job of that run is green too.
- **New and changed tests, run locally by name:**

  | Test | Result |
  | --- | --- |
  | `replayable_source` | 4/4 |
  | `ci_install` | 11/11 |
  | `base_layer_update` | 7/7 |
  | `rust_layer_update` | 4/4 |
  | `check_workflow` | 2/2 |
  | `update_shop` | 6/6 |
  | `xtask --test release_workflow` | 10/10 |
  | `cargo xtask shop --check` | clean |

- **Same tests on the old code** (worktree at 91550a9 with its own `CARGO_TARGET_DIR`, the branch's tests copied in):
  - `replayable_source` fails 3/4. Only the `gh:` test passes, which matches what the report says.
  - `ci_install` fails 10/11 with CBK-0402. `an_answer_on_two_lines_is_refused` passes.
  - On d92158f, before `release.yml` existed, `release_workflow` fails 10/10 and `ci_install::run::the_files_of_the_release_workflow_are_installed` fails.
- **Each checks commit compiles on its own:** `cargo test --no-run -p codebase` and `-p xtask` pass on 91aca99, 329680b, 90cc8c9, d92158f and 952c316.
- **No differential or concurrency test** is named by the mission, so no 5x runs.

## Milestones

| Line | Covering check | Holds |
| --- | --- | --- |
| Obj. 1 / Acc. 3: `path:` note, relative source | `replayable_source::a_path_policy_says_it_is_not_replayable…`, `…moved_together_still_check`, `update_keeps_a_relative_path_source_relative` | For `new` only. False after `update`/`add` of an existing repository (B1). |
| Acc. 1: `gh:` replays on a fresh clone | `replayable_source::a_gh_policy_is_recorded_as_is_and_a_fresh_clone_checks_from_it`. Redone by hand: fake `github.com` through `insteadOf`, tag `v7.0.0`, `rust-workspace`, clone, original removed, empty `HOME`, `check` conform. | Yes. The real GitHub run is post-merge step 3. |
| Obj. 2: install step, `codebase_install` | `ci_install` (11), golden `check-from-release.yml`, `check_workflow`, `base_layer_update::update_from_base_1_2_0_of_a_release_tag_installs_the_new_tag` | Yes |
| Acc. 2: actionlint, runner install | actionlint by hand only (report). Runner half is post-merge step 3. | Partly (post-merge) |
| Obj. 3: release workflow and docs | `xtask/tests/release_workflow.rs`, `ci_install::run::the_files_of_the_release_workflow_are_installed`, `docs/release.md` | Yes. The checker can be bypassed (N2) but the committed file is right. |

The post-merge steps in the report (tag, `release` run, scratch repository on a runner, fresh clone) are exactly the parts of acceptance 1 and 2 that need a published release.

## What I tried to break

**1. The install step under bash.** I extracted the step from the golden and ran it with `--noprofile --norc -eo pipefail` and a fake https-only `curl`, in /tmp.

- Good asset: installed.
- Refused, with nothing added to `GITHUB_PATH`:
  - tampered binary
  - missing `.sha256` (curl 22)
  - empty file
  - another file named on the first line
  - name with a suffix, with `./`, or with dots in place of dashes
  - CRLF line ending
  - upper-case hex
  - 65 hex digits
- A version of `v1;id`, `v1$(id)`, `../v1`, `-v1`, an empty string, one with a space, newline, `?` or `#`, or `..` is refused before any download.
- `v1..` passes the check, but it is a harmless path segment and not a valid git tag.

Through the real binary, git tags `v1$(id)` and `v1"x` in a fake `gh:` source give the error step, not a pinned version: no injection.

- `--proto '=https'` also covers redirects.
- No token is used.
- The top-level permission is `contents: read`.

**2. `release.yml`.**

- Every action pin was checked with `git ls-remote` against its tag:
  - checkout `11bd719…` = v4.2.2
  - upload-artifact `ea165f8…` = v4.6.2
  - download-artifact `d3f86a1…` = v4.3.0
- `github.ref_name` reaches `run:` only through `env`.
- `publish` (the only job with `contents: write`) checks nothing out.

**3. J1 by hand.** `new` with a sibling policy, a symlinked policy, a symlinked parent of the target, or a relative `--policy` always records `../../pol/layers/…`. After `git init`, `check` is conform, and stays conform after moving the repository and the policy together. `update` with no layer change keeps the source relative. Then B1.

## Tests changed after their commit

All are named in the report. None was weakened.

- `replayable_source`: the setup moved, and an exact-path assertion was added.
- `ci_install` tampered test: it now reads standard output too, with a stricter text.
- Base 1.2.0 to 1.3.0 tests: in `update_from_base_1_1_0…`, "unchanged" became "equals the golden, and only the install step differs", which is stricter.
- `rust_layer_update`: the 1.2.0 `checks: write` assertion is kept as its own assertion on the changelog.
- `update_shop` and expected outputs: versions shift by one, nothing else changes.

## Process checks

- Tests were committed before the code (91aca99 before 2222267, 329680b before 7984155, d92158f before 692b482). The version follow-ups in 90cc8c9 are named in the report.
- Every file is inside `touches`. The changes to the mission's own `touches` and `needs_owner` are the owner's and orchestrator's commits.
- No decision was edited. No dependency was added. No secret is in the diff.
- `examples/` matches `cargo xtask shop --check`.

## Notebook candidates

- N1. NB-0110 N3 still stands: a repository in /tmp with the policy in /home records `path:../../../../home/claude/codebase/layers/base`. That is relative, so it meets acceptance 3 to the letter, but it spells the home path. The test now avoids that layout.
- N2. `xtask/tests/release_workflow.rs:49-52,163` treats `|-`, `|+` and `|2` as plain values and reads their content as keys. For example, `clean: |-` followed by `persist-credentials: false` passes with 0 problems, while YAML keeps the credential. The check that `publish` runs no repository code is only a search for `cargo ` and `actions/checkout`: `git clone … && ./script` and a pinned `forgeron-sh/codebase/...@<sha>` action both pass.
- N3. The install step's regex `  \*?` cannot match the binary form `hash *name` written by `sha256sum -b`: there is one space before the `*`, not two. It fails closed. Only the first line of the checksum file is read.
- N4. With a `path:` policy changed in place, a new question makes `update` fail with CBK-0403, because the old render uses the new template (DEC-0050, also true before this mission). NB-0110 N4 describes such CI as "red after update", but the update itself fails first.
- N5. A tag with characters outside the allowed set gets the message "no layer is read from gh:forgeron-sh/codebase@<tag>", which is misleading.
- N6. The generated `check.yml` still uses `actions/checkout@v4.2.2` by tag, not by commit (this was already the case before this mission).
