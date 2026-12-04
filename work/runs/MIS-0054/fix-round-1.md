# MIS-0054 fix round 1

Merged origin/claude/optimistic-ptolemy-frzxhv first (review, ci.yml revert, gitleaks allowlist). Tests committed before code (`0a1a875` then `3d11498`). No new `key_schema`, no change to the encoding or to the key of any valid state: the goldens `tests/expect/cache/repo-*.json` and the corpus are untouched and pass.

## B1: lossy UTF-8
- `codebase_vcs::ListedFile` has a new `non_utf8` flag; `list_files` no longer converts silently (the path shown has U+FFFD, the flag says it names no file). Test in `crates/codebase-vcs/tests/files.rs`.
- `DiskTree` reports such a name as `Stat::Unreadable("its name is not valid UTF-8")`, and a link target that is not UTF-8 the same way. A selected one, or one in a project the task depends on, makes the task keyless with CBK-0601 and a reason naming UTF-8. Manifests, lockfiles and global files go through the same path.
- `env_hashed` hashes `OsStr::as_encoded_bytes`: the same bytes for any UTF-8 value (a test asserts a UTF-8 value gives the same JSON as before), different bytes for different invalid values.
- Tests in `explain_hash.rs`, real git repositories, one per site: selected file name, `hashed` value (`a\xff` against `a\xfe`), link target, dependency-project file name.

## B2: submodules
- Gitlinks stay in the listing (`Stat::Submodule`). A task is keyless, CBK-0601, "a submodule is selected: <path>; schema 1 does not read the commit of a submodule", when an input reaches a gitlink path, or when a project it depends on holds one. Not keyed by commit id (new component, new schema: for the notebook).
- Tests: a submodule under a selected glob gives no key before and after its commit moves; a submodule under `app/docs`, selected by nothing, leaves the keys unchanged when its commit moves; a submodule in `core` gives `lib#build` CBK-0601 and `app#build` CBK-0603 (it needs `lib#build`), `core#build` and `other#build` keep their key.
- `docs/cache.md`: the sentence "a submodule is not there" replaced; the keyless list and the CBK-0601 line say it.

## Non-blocking, done
- N2: Limits line on `core.autocrlf` and `eol`, pointing to `* text=auto eol=lf`.
- N8: Limits line, the platform is the id as written (`linux-x64` and `linux-x64-gnu` give two keys).
- N4: the identity test now asserts the `toolchain` component differs for the two archives and is equal for the same one; the cwd test asserts two projects have two `cwd` components.
- N5: the `CODEBASE_BLESS` switch is gone from the comparison test; `write_the_expected_files` is an `#[ignore]` test (`cargo test -p codebase --test explain_hash write_the_expected_files -- --ignored`).
- Extra: a documented Limits line that a `hashed` value is hashed as raw bytes.

Left for the notebook: N1, N3, N6, N7, N9, N10 (as told), plus keying a submodule by its gitlink commit.

## Tests changed after their commit
Only in the round's own tests: the two dependency tests first asserted CBK-0601 for `app#build`; it needs `lib#build`, so CBK-0603 is the right answer and is now asserted; a one-element loop was rewritten for clippy.

## Gate (Linux, own CARGO_TARGET_DIR, CARGO_PROFILE_DEV_DEBUG=0)
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo nextest run --workspace --locked` (1712 passed, 11 skipped, before the last clippy-only edit; `explain_hash` re-run after it: 44 passed, 1 ignored), `cargo xtask shop --check`, `cargo deny check`, `cargo xtask lint-selftest`, `codebase check` (0 errors, 0 warnings, 1 info): all clean. gitleaks not run, as told. No em dash.

Only Linux was available: the UTF-8 tests are `cfg(unix)` (a non-UTF-8 name cannot be made on Windows or macOS), the submodule tests are not and run wherever CI runs them.
