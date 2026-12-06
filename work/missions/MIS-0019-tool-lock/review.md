# MIS-0019 review (light lane)

Verdict: valid. Reviewed commit 7b092fd. No blocking finding.

## Commands (Linux, CARGO_TARGET_DIR=/tmp/target-rev-0019)

- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 711 run, 711 passed, 7 skipped (the coder's numbers hold).
- `cargo xtask shop --check`: exit 0. `cargo deny check` is run inside the suite (`xtask::j2 cargo_deny_check_passes`, pass).

## Milestones

| Id | Covering check, read | Holds |
| --- | --- | --- |
| J1 | `codebase-template/tests/lock.rs` (two-tool fixture round trip, root lock and `examples/*` unchanged, unknown/missing/mistyped keys with line), `codebase-tools/tests/tool_lock.rs`, `lock_schema.rs` | yes |
| J2 | `codebase-tools/tests/lock_checks.rs`, one test per check with code, key and line; `frozen` ok, missing tool and platform named; macOS lock verifies for `linux-x64-gnu` | yes |
| J3 | `codebase/tests/check_tools.rs` (missing entry, stale hash, TOFU, `allow_tofu = false` also from a layer, no-tool repository not checked), `update_tools.rs` (update, conflict then `--continue`, conflict then `--abort`), `codebase-contract/tests/tools.rs` (keys, strictest wins, schema) | yes |

The coder ran `update_tools` on the pre-change code: two of the three tests fail there, so they can fail. The `--abort` test passes before the change because git restores the tree; it is a weak check of the code, which is as the coder says.

## What I tried to break

- Scratch crate outside the repository on `write_lock`/`parse_lock`/`check_lock`: names and ids needing quotes, quotes, backslash, newline, DEL and non-ASCII in values, CRLF input: write then read then write is identical, CRLF input reads. Out-of-order input is written back sorted (canonical, fine).
- Check boundaries (version, URL, `verified`, hash): ranges, aliases, empty, trailing space, `HTTPS://`, `https://` alone, uppercase hex, 63/65 digits, `sha256:` prefix, `tofu:x`, `checksums:`: every one gives the expected code. Exceptions are in the notebook.
- Scratch git repository, `codebase check`: a lock with no tools and no `[toolchain.tools]` that has a syntax error gives CBK-0441 (see notebook).
- Error codes: every `CBK-04xx` definition grepped across `crates/*/src`. 0400 to 0426 (template, update), 0427 to 0440 (tools), 0441 to 0455 (new): each defined once, no collision. The contract keys reuse CBK-0108 and CBK-0109.
- `allow_tofu`: `merge` sets `Some(false)` whenever either side was explicitly `false`, so a later or a three-layer merge cannot loosen it; covered by `a_repository_cannot_loosen_what_a_layer_forbids_even_without_locking`.
- MIS-0018 test edit: the diff only adds a filter that skips files named `check-*.txt`; the count and the assertion are unchanged. Not a weakening.
- Process: tests committed before code in all three milestones (the first test commit carries compiling stubs only: `parse_lock` returns an empty list, `write_lock` an empty string). Every touched file is inside `touches` (plus `Cargo.lock`, `work/`). The mission diff is status and Log only. `examples/` untouched. No decision edited. No secret in the diff. No new crate; the new edges of `Cargo.lock` are workspace-internal and `sha2` (workspace dependency, already present).

## Blocking findings

None.

## Notebook candidates

1. `crates/codebase/src/extends.rs:169`: `codebase lock` reads the existing lock with `Lock::parse(..).ok()` and falls back to no tools. If the lock cannot be parsed (bad `[[tool]]` structure, other error), the rewrite silently erases every `[[tool]]` entry. Better to refuse or warn. Not blocking: the lock was already invalid and git holds it.
2. `crates/codebase/src/tool_check.rs` (`findings`): a repository with neither `[toolchain.tools]` nor `[[tool]]` but a syntactically broken `codebase.lock` gets a `tool-lock` error (CBK-0441), where the Constraints say such a repository is not checked. Defensible (the lock is broken), but not what the text says; decide and write it down.
3. `codebase-tools` `check_lock`: versions `1.0.0-`, `1.0.0+`, `01.0.0`, `1.0` are accepted as exact; URL `https://x y` (a space) is accepted. Lax, not in the contract's list of checks. NB-0016 (URL hygiene) belongs to MIS-0020.
4. `crates/codebase-tools/tests/manifest.rs`: the filter skips by the `check-` prefix, so an expectation of an invalid manifest named `check-*.txt` would escape the count. Narrow the filter to the three known files.
5. Not run: macOS and Windows (byte-for-byte on the three systems rests on LF-only writing and the CRLF test I ran on Linux).
