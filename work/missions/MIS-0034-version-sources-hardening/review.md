# MIS-0034 review (reviewer, light lane)

Branch `claude/mis-0034-version-sources-hardening` at bfe0cf3, against the contract at 95ed663.

## Verdict: valid

No blocking finding. Every milestone line has a check that can fail, CI is green on the three systems, and the riskiest invariant (H3: same results, errors and codes as the old reader) held under a differential attack of 600 237 comparisons.

## Command results (local, Linux)

- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 1160 tests run, 1160 passed (1 slow), 9 skipped.

## CI (pull request #57, head bfe0cf3)

| Workflow | Run | Linux | macOS | Windows |
| --- | --- | --- | --- | --- |
| `ci` | 46613192934 | success | success | success |
| `tools-real` (real Bun and Node) | 46613192977 | bun success, node success | bun success, node success | bun success, node success |

The `tools-real` Bun job ran its two tests (not skipped), including `latest_of_bun_is_its_newest_bun_v_tag`, through the new `-c http.lowSpeed*` arguments.

## Milestones

| Line | Covering check | Can fail? |
| --- | --- | --- |
| J1 H1 arguments | `codebase-vcs` unit `tags::tests::the_listing_of_names_is_bounded_by_a_low_speed_limit` (exact argument vector, `-c` before `ls-remote`); the bare-repository tests and `tool_cli` git-tags tests run through `list_tag_names` | yes, the vector is asserted whole |
| J1 H1 doc comment | `list_tag_names` comment now says git's order is kept and no duplicate removed, matching `parse_names` | read |
| J1 H2 | `latest.rs` unit `a_core_number_above_u64_is_ranked_by_its_value` (tags, template, index, minor, patch, `u64::MAX`+1, leading zero); tags part of `the_tags_of_a_repository_give_their_newest_stable_version`; `tool_cli::outdated_ranks_a_version_above_u64_by_its_value` (index and tags, end to end) | yes |
| J1 H4 | `a_template_says_where_the_version_starts_and_no_v_is_removed_after_it` (incl. `v24.22.3` in an index); `latest_in_tags` with `bun-vv9.9.9`; `tool_cli::a_v_after_the_template_is_not_removed` | yes |
| J1 Bun and Node fixtures | `tools-real` on the three systems; existing `json-index` / git-tags tests unchanged | yes |
| J2 | old `read_index` tests unchanged and passing; pinning test `an_index_entry_keeps_only_the_string_under_its_key`; peak memory before/after in the report | yes |
| J3 H5 | bin unit `tests::the_help_of_tool_add_says_latest_is_for_every_source`; `docs/tools.md` BOM sentence; `docs/store.md` CBK-0501 entry | yes (see N1 for the wording) |
| J3 the rest | nextest, clippy, `xtask lint-selftest` and `shop --check` (both run inside nextest), CI green on three systems | yes |

## What I tried to break

1. **H3 parity (the riskiest).** In a scratch crate outside the repository I included the branch's visitor code verbatim (`IndexSeed` .. `AnyValue`) and a copy of the old `Value`-based reader, and compared their outcome (not JSON with the exact serde_json message, not an array, entry N not an object, or the list of strings, the entry count and the skipped count) on 200 079 documents with three paths each (`version`, `x`, `é`): nesting at 120, 125-130 and 200 levels in a passed-over value, under `path` and at top level; duplicate keys in both orders; `version` keys; lone surrogates and invalid UTF-8 in keys, in the value under `path` and in passed-over values; `1e400`, `-1e400`, `18446744073709551616`, 30-digit integers, `-0`; trailing commas, trailing garbage, a BOM, an empty document, a non-object before invalid JSON; plus 200 000 random documents with truncation, byte flips, deletions and trailing bytes. Result: **0 differences** in 600 237 comparisons (506 034 not JSON, 7 632 not an array, 7 743 not an object, 78 828 read).
2. **H3 memory.** Same scratch binary, 8 388 601-byte `[{"a":1},...]` document: old reader `VmHWM` 731 176 kB, new 10 360 kB (the document itself is 8.2 MB of that). This confirms the report's order of magnitude (739 528 kB to 18 804 kB through the public API).
3. **H4 on the real data.** `git -c http.lowSpeedLimit=1 -c http.lowSpeedTime=60 ls-remote --tags --refs -- https://github.com/oven-sh/bun.git` (the exact new argument form, real git on Linux) lists 268 tags, none starting with `bun-vv`; the newest `bun-vX.Y.Z` is `bun-v1.4.5`, so H4 cannot change Bun's answer. The real `https://nodejs.org/dist/index.json` (886 entries, the reader gives 886 strings, 0 skipped, old and new identical) has no core number above 104, so H2 cannot change Node's answer.
4. **H1 on Windows.** The arguments are separate `argv` items passed through `run_bytes` (no shell, no quoting); the Windows `ci` and `tools-real` bun jobs pass.

## Process checks

- Tests before code: J1 tests 03331de before code dcec93f; the H3 pinning test in 03331de before f3629c6; H5 test 26744b7/f3c1608 before 34b6299. Tests changed after their commit are named in the report (the "(cached answer)" assertion, the `--help` test turned unit test, one BOM assertion added). No assertion weakened.
- No decision edited; the mission file got only its status and Log.
- Dependency: `serde` (workspace, `=1.0.229`, MIT/Apache) added to `codebase-store`; no new third-party crate. `Cargo.lock` gains one line (outside `touches`, see N2).
- `examples/` untouched; no secret in the diff; no `unsafe`, `unwrap`, `expect` or indexing added in library code.

## Notebook candidates

- **N1.** `docs/tools.md` (BOM sentence) names the code by its constant `codebase_store::codes::RELEASE_UNREADABLE` and points to `docs/store.md`, not by the literal `CBK-0501` the contract's H5 asks for. Naming it literally fails `crates/codebase-tools/tests/schema.rs::every_code_of_the_crate_is_listed_and_listed_once`. The meaning of H5 is met; the owner should know the contract wording was not followed to the letter, and future contracts should put such codes in `docs/store.md` or `docs/cli.md` (NB-0054 already says so).
- **N2.** `Cargo.lock` is outside `touches`; the change is the forced consequence of the allowed `serde` dependency (NB-0054).
- **N3.** `crates/codebase-store/src/latest.rs`, test `an_index_entry_keeps_only_the_string_under_its_key`: the case commented "An escaped key is the key it names" uses `br#"[{"version": "3.0.0"}]"#`, which has no escape, so it does not test what it says. The behaviour is right (my differential covered `version`), but the test would not catch a regression there.
- **N4.** `read_index` relies on `AnyValue` going through `deserialize_any` to keep number range checks and recursion depth identical to a `Value` parse; that holds only while `serde_json` keeps `arbitrary_precision` off (today `default-features = false, features = ["std"]`, unified with `alloc` from schemars). Enabling `arbitrary_precision` anywhere in the workspace would route numbers through `visit_map` and change the shape errors.
- **N5.** The low-speed limit bounds a stalled HTTP transfer only; whether a TCP connect or TLS handshake that never completes is covered by curl's low-speed check was not verified here (no slow-server test, as the contract allows). Documented as "not an overall deadline" in `docs/tools.md`; a full deadline stays out of scope (NB-0050).
