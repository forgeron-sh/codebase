# MIS-0034 report (coder)

Branch `claude/mis-0034-version-sources-hardening`, from the contract at 95ed663. Lane `light` (T1). No spike.

The harness refused the coder's write of this file; the coder returned its text and the orchestrator committed it unchanged.

## What was built

**H1, bounded `git ls-remote` (J1).** `codebase_vcs::list_tag_names` now runs `git -c http.lowSpeedLimit=1 -c http.lowSpeedTime=60 ls-remote --tags --refs -- <url>`. The 60 is the public constant `codebase_vcs::LS_REMOTE_LOW_SPEED_SECONDS`. The arguments come from a private `names_arguments(url)`. A transfer that stays below one byte per second for 60 seconds is ended by git, and the error is the one `run_bytes` already gives (`GitErrorKind::Failed`, CBK-0460 in `tool add` and `tool outdated`). `run_bytes` and `list_tags` are unchanged. The doc comment now matches the code: git's order is kept, nothing is sorted and no duplicate is removed. `docs/tools.md` documents the constant and the limit. It also says that git's `GIT_HTTP_LOW_SPEED_*` variables take precedence, as git documents. `docs/cli.md` no longer says "no timeout of Codebase's own".

**H2, no silent drop (J1). Ranked by value.** `candidate` (`crates/codebase-store/src/latest.rs`) keeps each core number as its digits in a `Number<'a>(&str)`. `Number` is ordered by length, then by bytes; leading zeros are still refused, so this is the numeric order for any size. No new dependency was needed. `99999999999999999999.0.0` now wins over `1.0.0` in an index, among tags and through a template. `docs/tools.md` states the rule.

**H4, no `v` removed after a template (J1).** With a template, the version is exactly what `{version}` matched. Without one, a leading `v` is removed as before. `bun-vv9.9.9` under `bun-v{version}` is no longer a candidate. The cached-answer path (`latest_in_tags_cached`) re-reads through the same function. `docs/tools.md`, `docs/cli.md` and `docs/store.md` state the rule. `github-releases` is not affected: `version_of` in `releases.rs` never removed a `v`.

**H3, index memory (J2).** `read_index` no longer builds a `serde_json::Value`. It runs a `DeserializeSeed`/`Visitor` chain over `serde_json::Deserializer::from_slice` (`IndexSeed`, `EntrySeed`, `KeySeed`, `StringSeed`, `AnyValue`) and keeps only the string under `path` of each entry, the entry count, the skipped count and the first shape problem.

- The "not an array" and "entry N is not an object" problems are recorded rather than returned at once. The whole document is still parsed and `end()` is checked, so a document that is not JSON gives the "not JSON" error exactly as before, wherever its first shape problem is.
- Passed-over values go through `AnyValue` (`deserialize_any`), not `IgnoredAny`: `serde_json` skips `IgnoredAny` numbers without a range check, so `1e400` would have been accepted where `Value` refused it.
- A key given twice keeps its last value, as `Value`'s map did. Keys are compared after their escapes are decoded.

`codebase-store` gains `serde.workspace = true`, a workspace dependency, not a new third-party crate; it adds one line to `Cargo.lock` (outside `touches`; NB-0054).

**H5, texts (J3).** The help of `tool add` says that `latest` is the newest release of the source of the tool's versions, whatever the source (GitHub releases, a JSON index or git tags). `docs/cli.md` does not repeat that help. For the byte-order mark (behaviour unchanged, now pinned by a test): `docs/tools.md` says such an index is refused as not JSON, with the error named by its constant `codebase_store::codes::RELEASE_UNREADABLE`; `docs/store.md`, in its CBK-0501 entry, names the byte-order mark. The number CBK-0501 cannot appear in `docs/tools.md`: the existing test `codebase-tools/tests/schema.rs::every_code_of_the_crate_is_listed_and_listed_once` fails on any code that is not one of `codebase-tools`. The intent is met without weakening that check (NB-0054).

## Peak memory, 8 MiB index (J2)

Method of `work/runs/MIS-0031/review.md`: a scratch crate outside the repository, built `--release` against the worktree's `codebase-store`, calls the public `latest_in_index` with a fake transport serving an index just under `MAX_INDEX_BYTES` (8 388 601 bytes), and reads the process peak (`VmHWM`). The process already holds the document twice (about 10.5 MB before the call), and `latest_in_index` writes and re-reads the file.

| Index entries | Before (95ed663) | After (f3629c6) |
| --- | --- | --- |
| `{"a":1}` ×1 048 575 (the review's case) | 739 528 kB | 18 804 kB |
| `{}` ×2 796 201 | 114 232 kB | 18 932 kB |
| `{"version":"1.0.0"}` ×419 430 (all kept) | 326 652 kB | 42 692 kB |

From about 88 times the document size to about 2.2 times in the review's case; about 5 times in the worst case, where every entry is kept.

The code before and after was also compared on 440 documents, each read with three `path`s (1 320 results): 40 hand-written edge cases (truncations, trailing bytes, `1e400`, a lone surrogate, invalid UTF-8, a BOM, nesting at 120, 130 and 200 levels, escaped keys, duplicate keys) and 400 random ones, some corrupted. Every result was identical (code, message, release, skipped count), except the intended H2 case `99999999999999999999.0.0`. This ran in a scratch directory and was not committed.

## Milestones and checks

| Milestone | Check | Result | Failed before? |
| --- | --- | --- | --- |
| J1 H1 | `codebase-vcs` unit `tags::tests::the_listing_of_names_is_bounded_by_a_low_speed_limit`; the bare-repository tests (`codebase-vcs/tests/tags.rs`, the `git-tags` tests of `tool_cli`) pass through the new arguments | pass | yes (no `-c`) |
| J1 H2 | store units `a_core_number_above_u64_is_ranked_by_its_value` (tags, template, index) and the tags part of `the_tags_of_a_repository_give_their_newest_stable_version`; `tool_cli::outdated_ranks_a_version_above_u64_by_its_value` | pass | yes (`1.0.0` chosen) |
| J1 H4 | store unit `a_template_says_where_the_version_starts_and_no_v_is_removed_after_it` (also `v24.22.3` in an index gives `24.22.3`); `tool_cli::a_v_after_the_template_is_not_removed` | pass | yes (`9.9.9` chosen) |
| J1 Bun and Node fixtures | `latest_of_git_tags_reads_the_tags_through_the_template`, `outdated_reads_git_tags_through_the_template`, `the_bun_template_skips_the_other_tags_of_the_repository`, the `json-index` tests, `registry.rs` | unchanged, pass | n/a |
| J2 | the existing `read_index` tests unchanged; new pinning test `an_index_entry_keeps_only_the_string_under_its_key`; the measurement; the differential comparison | pass | the pinning test passes before and after, as intended |
| J3 H5 | `codebase` bin unit `tests::the_help_of_tool_add_says_latest_is_for_every_source`; the docs | pass | yes |
| J3 the rest | fmt; clippy `-D warnings` clean; nextest 1160 passed, 9 skipped; `cargo deny check` ok; `cargo xtask lint-selftest` passed; `cargo xtask shop --check` exit 0 | pass locally | CI on the draft PR |

## Tests fixed after their commit

- `tool_cli::a_v_after_the_template_is_not_removed` (03331de): its last assertion expected "(cached answer)" after `tool add`, which keeps no answer in the cache; fixed to the plain line in dcec93f. Nothing loosened.
- The H5 test was first an integration test running `codebase tool add --help` (26744b7); the binary is built without clap's `help` feature, so in f3c1608 it became a unit test of `main.rs` reading the argument's help from `command()`. It failed before the text change.
- One assertion added to a J1 test in 34b6299: the BOM case. It passes before and after.

## Where the mission left room

- H2: ranked by value; no dependency needed.
- H1: the doc comment made to match the code.
- The H3 pinning test went into the J1 tests commit (03331de), ahead of the J2 code.
- The J1 tests commit carries `names_arguments`, extracted with the old arguments, so that the H1 test compiles and fails there.

## Not done / out of the paths

- `Cargo.lock` gained one line (`serde` under `codebase-store`), forced by the dependency the contract allows.
- `work/notebook/NB-0054-*.md`, written at the orchestrator's request.
- No stop condition met.
- CI runs on pull requests only; the orchestrator opens the draft PR. Status stays `running` until the three systems are green, then `review`.
