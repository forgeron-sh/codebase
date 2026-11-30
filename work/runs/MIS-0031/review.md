# MIS-0031 review (reviewer, light lane)

Branch `claude/mis-0031-version-sources` at 730f5f4 (PR #53), against the contract at 23beeac.

## Verdict: valid

No blocking finding. Every milestone line has a check that can fail and fails on the code before. One clause of J2 ("tags matched by the template") holds only in `codebase-store`, not through the commands, because the manifest format has no `tag` for `git-tags`. That is a gap in the contract, not a false line (see "Point 1"). Before the Bun mission starts, the owner should know that **on the real Bun repository, `tool add` today answers `0.1.1`** (an old `v0.1.1` tag) without an error.

## Commands

| Command | Result |
| --- | --- |
| `cargo fmt --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo nextest run --workspace --locked --no-fail-fast` | 1120 run, 1120 passed, 9 skipped (this includes `xtask::j2 cargo_deny_check_passes`, `lint_selftest_passes` and `shop a_fresh_generation_equals_the_committed_examples`) |
| CI check-runs of 730f5f4 | `check` and `node` on ubuntu-2404, macos-15 and windows-2025: success (6/6); `Proof`: skipped |

## Milestones

| Line | Covering check (read) | Can fail / failed before |
| --- | --- | --- |
| J1 rule (V1) | `codebase-store` `latest::tests` (`the_newest_stable_version_wins_whatever_the_order_of_the_source`, `a_leading_v_is_removed_and_nothing_else_is_rewritten`, `a_pre_release_is_never_chosen`, `build_metadata_is_ignored_for_order_and_loses_to_the_same_version_without_it`, empty and all-pre-release, template) | yes; stubs at 18f4966 |
| J1 `json-index` add | `tool_cli::latest_of_a_json_index_is_its_newest_stable_version_without_the_v` (fixture: alpha and rc first, `v`, `+build.7` next to `v2.10.0`, two entries with no string version, which are skipped) | yes; CBK-0500 before |
| J1 errors | `tool_cli::a_json_index_without_a_stable_version_is_an_error_naming_it` (`[]`, all pre-release, an object, 8 MiB + 1) | yes |
| J1 outdated | `tool_cli::outdated_reads_a_json_index` (exit 10, then exit 0 from the cache), `outdated_with_an_index_without_a_stable_version_says_so`, `frozen_ci::outdated_says_newer_equal_and_cached` | yes; "not checked" before |
| J2 `git-tags` | `codebase-vcs` `lists_the_names_of_the_tags_once_each_from_a_bare_repository`, `names_are_read_from_the_tag_lines_and_peeled_lines_are_not_names`; store `latest_in_tags` tests (template `bun-v{version}`); `tool_cli::latest_of_git_tags_is_the_newest_stable_tag`, `git_tags_without_a_stable_version_are_an_error_naming_the_repository`, `outdated_reads_git_tags_and_keeps_the_answer`, `outdated_with_unreachable_tags_or_offline_is_an_environment_failure` | yes; CBK-0500 and "not checked" before. The template is tested in the store only (Point 1) |
| J3 V4 | `setup::setup_refuses_a_tool_it_cannot_extract_before_any_download_or_write` (`acme-xz` alone and after `acme`: exit 1, no lock, contract unchanged, store empty, `server.total() == 0`) | yes; the lock was written before |
| J3 V5 | `tool_cli::an_artifact_setup_cannot_extract_is_refused_with_both_files_unchanged` (existing lock byte for byte); `NOT_EXTRACTABLE` rename; `docs/fetch.md:56,141`, `docs/cli.md:27` | the lock check is a regression guard (passes before too, as NB-0046 expected) |
| J3 rest | fmt, clippy, nextest, deny, lint-selftest, shop --check | run above |

## Point 1: the `git-tags` tag template

The contract assumed a manifest key (`tag = "bun-v{version}"`) that does not exist. `Versions::GitTags` has only `url`, and `schema/codebase-tool-manifest-1.json` is generated and kept in step by `crates/codebase-tools/tests/schema.rs`. Adding the key would have changed `schema/`, which is outside `touches`. The template is implemented and tested in `codebase_store::newest_release` and `latest_in_tags`. `crates/codebase/src/tool_common.rs:362` passes `None`, so a tag is taken whole.

Judgement: the J2 line is **not false**. V3 reads "matched against the manifest's tag template *if it has one*, else taken whole". No manifest can have one, and taking the tag whole is the behaviour tested end to end. V1 asks for the rule to be written and tested once in the store, and there the template branch is tested. But the line is **hollow at the command level**: no command test can exercise the template, and the Objective's motivation (Bun) is not met. The coder did not set the mission `blocked` (AGENTS.md: a wrong contract means blocked). Instead the coder disclosed the gap in the Log, in `docs/tools.md:70` ("`bun-v1.2.3` is not") and in NB-0047. Given that the Bun manifest is explicitly out of scope, I accept that choice and classify it as non-blocking. It is a must-do for the next mission.

A test outside the repository makes the gap concrete: the debug binary with no loopback, `acme-git.toml` with `url = "https://github.com/oven-sh/bun.git"`, then `tool add acme-git@latest`. It printed ``latest is 0.1.1 (tag `v0.1.1` ...)``. The command does not report "no release". It quietly picks a stale tag that happens to be `v`-prefixed. With `https://github.com/BurntSushi/ripgrep.git` it gave `16.0.0` (correct). The Bun mission must add the key before any manifest uses `git-tags` for Bun, and its tests should include a repository that mixes `v*` and `bun-v*` tags.

## What I tried to break

Everything below ran with the debug binary, from `mktemp -d` under the scratchpad, with a Python HTTP server behind `CODEBASE_TEST_LOOPBACK`. Scratch and target were deleted afterwards.

**V1/V2, `tool add acme-json@latest` against served indexes (19 rule cases and 11 document cases):**

- Correct in all of these cases:
  - Pre-releases are never chosen.
  - `1.0.0+b`, `1.0.0+a`, `1.0.0+c` gives `1.0.0+a` (byte order, independent of source order).
  - `1.0.0`, `v1.0.0`, `1.0.0` (duplicates) gives `1.0.0`.
  - `V9.0.0`, `v09.0.0`, `9.0.0.0`, `vv2.0.0`, `2.0.0+`, `" 2.0.0"`, `"2.0.0 "`, `"2.0.0\n"`, fullwidth `２.0.0` and a version with an ANSI escape are all rejected, so `1.0.0` is chosen.
  - `[]` and all-pre-release give CBK-0502 naming the URL.
  - `{...}`, `null`, `"1.0.0"`, an empty body, trailing bytes, a UTF-8 BOM and a truncated array all give CBK-0501.
  - 200 000 levels of nesting inside an entry give CBK-0501 "recursion limit exceeded" (no stack overflow).
  - A 5 MB version string is skipped.
  - A duplicate key in an object: the last value wins (serde_json).
- `99999999999999999999.0.0` (above `u64`) is silently not a candidate, and `1.0.0` was chosen. Semantic-version precedence would put it first; `18446744073709551615.0.0` is accepted. This deviates from V1 and from `docs/tools.md:72`, with no practical impact (notebook).
- `2.0.0+a+b` is accepted and pinned verbatim. It is "exact by the rule of the lock" but not valid semver build metadata (notebook).
- Memory: an index of 8 388 589 bytes (under `MAX_INDEX_BYTES`) made of `{"a":1}` entries made the process peak at **~730 MB RSS** (`ru_maxrss` 746 612 KB, 1 048 571 entries skipped). With `{}` entries the peak was ~110 MB. `crates/codebase-store/src/latest.rs:182` parses the whole document into `serde_json::Value`. The documented purpose of the limit is that "a hostile or broken server cannot exhaust" memory, and an 8 MiB cap still allows about 90x amplification. V2 asks only for a size limit, so this is not blocking (notebook).

**V4, `setup` (3 contract shapes x 2 table orders):**

1. Run `setup` once so `acme` is locked (with no `[toolchain] platforms`, with `["windows-x64"]`, and with `["linux-x64-gnu", "windows-x64"]`).
2. Add `acme-xz` first or second in `[toolchain.tools]`.
3. Run `setup --platform windows-x64`, then `setup --platform linux-x64-gnu`.

In every case where a platform being locked was `tar.xz`, the result was exit 1, one CBK-0490 per such platform, **0 requests**, and `codebase.toml` and `codebase.lock` byte for byte equal (sha256). This also covers the mixed case: `acme` is fine and `acme-xz` is not, so neither is downloaded. With a contract limited to `windows-x64`, setup on Windows legitimately locked the zip. A later `--platform linux-x64-gnu` was refused with 0 requests and nothing written.

**V3 `http://`:** a manifest with an `http://` `git-tags` URL is refused at parse (CBK-0428). `git_url` refuses any non-`https` URL (CBK-0456). The `file://` rewrite is under `cfg(debug_assertions)` and needs both variables.

## Point 4: no timeout on `git ls-remote`

`crates/codebase-vcs/src/tags.rs:57` runs `ls-remote` through `run_bytes` with no deadline. DEC-0046 does not mention a timeout, and V3 asked for "the timeout that helper already applies", which is none. No milestone requires one, so this is **not blocking**. It is recorded in NB-0047 and `docs/cli.md`.

## Process checks

- Tests were committed before the code: 18f4966 then dca95b4, 4ed1c08 then 895a511, 3217777 then 340daed.
- Tests changed after their commit are all named in the report:
  - In `tool_cli.rs`: the literal codes became constants, and the expected contract is built from `add-exact.toml`.
  - In `setup.rs`: a doc comment only.
  - In `extract.rs`: the constant rename.

  No assertion was removed or weakened. The store's unit tests did not change between the tests commit and the code commits.
- Every touched file is inside `touches`, plus `work/` (Log, report, NB-0047).
- The mission changed only in `status` and the Log, and no decision was edited.
- `Cargo.toml`, `Cargo.lock`, `examples/` and `schema/` are unchanged, and no dependency was added.
- No secret appears in the diff.

## Notebook candidates

1. **Bun trap (for the Bun mission's contract):** without a `git-tags` `tag` template, `https://github.com/oven-sh/bun.git` resolves to `0.1.1`. Make the template key the first milestone, and test a repository that mixes `v*` and `bun-v*` tags. This extends NB-0047.
2. Memory amplification of `read_index` (`crates/codebase-store/src/latest.rs:182`): about 730 MB peak for an 8 MiB index. A visitor that keeps only the `path` string of each entry (and `IgnoredAny` for the rest) would bound memory to roughly the document size.
3. Version numbers above `u64::MAX` are dropped instead of ranked highest (`latest.rs:90`). Either compare numeric strings by length then bytes, or document the bound in `docs/tools.md`.
4. `2.0.0+a+b`, and build metadata outside `[0-9A-Za-z.-]`, are accepted as releases. This comes from the lock's exactness rule, not semver.
5. The doc of `list_tag_names` (`crates/codebase-vcs/src/tags.rs:42`) says "sorted by name, each once", but `parse_names` keeps git's order and does not deduplicate. The behaviour is correct with `--refs`; the wording should be tightened.
6. An index starting with a UTF-8 BOM is CBK-0501. That is acceptable, but could be said in `docs/tools.md`.
