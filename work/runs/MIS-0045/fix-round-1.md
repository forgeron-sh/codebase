# MIS-0045 fix round 1 (coder)

Base: 325c172 (review round 1, verdict not valid, one blocking finding B1). Plus the review's notebook candidate N2 on `xtask/tests/release_workflow.rs`.

## B1. `update` and `add` keep the lock's source equal to `extends`

**Checks first:** ffe1a38 adds two tests to `crates/codebase/tests/replayable_source.rs`. They build a repository the way the old binary left it: `demo_beside_a_policy`, then `codebase.toml` and `codebase.lock` both rewritten to the absolute `path:<scratch>/policy/...`, then committed. A guard asserts that `check` passes on it. Each test then bumps `base` in the policy directory and runs the new binary:

- `update_of_a_repository_with_an_absolute_path_source_keeps_it_as_extends_names_it`: `update --defaults`.
- `add_with_a_moved_absolute_path_source_keeps_it_as_extends_names_it`: `add crate foo --accept-moved-tag`.

Both assert that the lock's sources equal `extends`, that the first one is still the absolute spelling, and that `codebase check` exits 0.

**On 325c172 both fail.**
- `update` exits 2 with `CBK-0411 the layer path:/tmp/.../policy/layers/base is not in codebase.lock`.
- After `add`, the lock holds `path:../../policy/layers/base` while `extends` holds the absolute path.

**Fix (e6e7d42, `crates/codebase/src/scaffold.rs` only).** `locked()` is the entry point that `update.rs:905` and `add` call. It now records a `path:` source the way `extends` of the repository's `codebase.toml` spells it. It finds the `extends` entry that names the same physical directory (`physical()`, already used by J1) and keeps that text, whether relative or absolute. A directory that `extends` does not name gets the relative form, as before. `git:`/`gh:` sources are unchanged: `update` rewrites their reference in `extends` through `ReferenceChange` and in the lock from the resolved source, as before. `new` still writes relative through `locked_at`. `update.rs` is not touched.

The invariant now holds for every way a repository is written:
- `new`: both relative.
- `update` / `add`: the lock follows `extends`.
- `lock`: from `extends`.

The 6 tests of `replayable_source` pass, and so does the whole `cargo test -p codebase` (0 failures).

## N2. `release_workflow.rs`: block scalars, and code run by `publish`

**Checks first (37cbb86), 3 new tests:**

- `a_key_inside_a_block_scalar_with_an_indicator_is_its_content`:
  - `clean: |-`, `|+`, `|2`, `|2-`, `|-2` and `|`, each followed by an indented `persist-credentials: false`, must fail with "keeps its credential".
  - `|4` with content indented by 2 must be flagged as a block scalar problem.
  - `>-` stays outside the subset.
- `a_block_scalar_with_an_indicator_hides_no_following_key`:
  - With a header, two content lines and a blank line, the following key is still read and there are 0 problems.
  - An empty `|-` followed by the key at the same column is still read.
  - `persist-credentials: true` after a block scalar is still caught.
- `publish_running_code_of_the_repository_fails`:
  - Scripts in `publish` that must be refused: `git clone ... && ./repo/script`, `./script.sh`, `bash ../script.sh`, `gh repo clone`, `curl ... | sh`.
  - Actions in `publish` that must be refused: a pinned `forgeron-sh/codebase/.github/actions/x@<sha>`, and any other action.

**On 2f062a0's parent (37cbb86) all 3 fail.** The other 10 tests pass.

**Fix (2f062a0):**

- **Block scalars.** The reader accepts a literal block scalar header: `|` with at most one chomping indicator and at most one indentation indicator (1-9), in either order.
  - Content indent with an indicator: the key's column plus the indicator.
  - Content indent without one: the first non-empty line, which must be deeper than the key.
  - Empty lines belong to the scalar. The first less-indented line ends it and is read as a key.
  - A line between the key's column and the content indent is a problem.
- **`publish`.** It may use `actions/download-artifact@` only. Its scripts may not name `git`, `cargo`, `make`, a shell or interpreter, `curl`/`wget`, `source`/`eval`/`exec` or `docker`, nor run a `./` or `../` path. They may use `gh` only as `gh release create`.

The committed `release.yml` still passes. The new script rule is a denylist plus the action allowlist, so it is not a proof. It is enough to refuse the bypasses the review named.

## Tests changed after their commit

- `xtask/tests/release_workflow.rs`: in 2f062a0, only the module doc comment changed, to describe the new rules. No assertion was touched.
- `replayable_source.rs`: unchanged since ffe1a38.

No test was weakened.

## Commands

- `cargo fmt --all`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo test -p codebase`: green.
- `cargo test -p xtask --test release_workflow`: 13/13.
- `cargo test -p xtask`: only `j2` fails here (3 tests), because `cargo-deny` is not installed in this container. That is environmental and unrelated to these changes.
