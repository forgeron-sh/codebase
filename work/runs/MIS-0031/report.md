# MIS-0031 report (coder)

Branch `claude/mis-0031-version-sources`, from the contract at 23beeac.

## What was built

**One rule for `latest` (V1).** `codebase_store::newest_release(names, template)` (new module `crates/codebase-store/src/latest.rs`) is the rule, written once and tested there: a template (when there is one) is stripped first and a name it does not make is passed over; then a leading `v` is removed and nothing else; a candidate is exact by the rule of the lock and plain (`is_plain_version`), has a core of three numbers `X.Y.Z` without a leading zero, and no `-` anywhere after the core; the highest core wins, numbers compared as numbers; build metadata does not order and loses to the same core without it; between equal cores that all have it, the smallest string by bytes wins, then the smallest name, so the order of the source never decides. It returns the existing `Release` (`tag` as the source wrote it, `version`). No new dependency. The rule is in `docs/tools.md` ("Which version is `latest`", with "`latest` is the newest release, not the newest LTS").

**`json-index` (V2, J1).** `latest_in_index` fetches the document with `codebase_fetch::fetch_limited` (the transport `tool add` already uses, so `CODEBASE_TEST_LOOPBACK` works) within `MAX_INDEX_BYTES` (8 MiB, a public constant; over it the error is CBK-0463 rewritten to name `codebase_store::MAX_INDEX_BYTES`), into a temporary name of `tools/.downloads/` removed before it returns. The document must be a JSON array of objects (else CBK-0501, a non-object entry included); the version of an entry is the string under the top-level key `path`, looked up as written (a dotted name is not followed, said in the docs); an entry without it or with another kind of value is skipped and counted (`IndexAnswer::skipped`, said by `tool add`). No release: CBK-0502 naming the URL. `latest_in_index_cached` keeps the chosen name in `cache/releases/<sha256 of "json-index", the URL and the path>`, in the two-line format and for the 24 hours of the GitHub answer (`cache_path`, `kept`, `keep` and `now` of `releases.rs` became `pub(crate)`; the GitHub key is unchanged).

**`git-tags` (V3, J2).** `codebase_vcs::list_tag_names(url)` runs `git ls-remote --tags --refs -- <url>` through the existing `run_bytes` (same environment: `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`), refuses a URL that starts with `-` or is empty as `list_tags` does, and ignores `^{}` lines; `list_tags` is unchanged. The store cannot depend on `codebase-vcs` (`deny.toml`: only `codebase` wraps it), so `latest_in_tags(url, template, options, list)` takes the listing as a closure: offline it is not called (CBK-0457), its error is returned as it is, no release is CBK-0502 naming the repository. `latest_in_tags_cached` keeps the tag under `sha256 of "git-tags" and the URL` and reads it again through the template of the day. `StoreError::from_diagnostic` lets the caller give the closure's error. In `codebase`, `tool_common::git_url` lists only `https://` URLs (else CBK-0456); a failure of `git` (unreachable repository, or no `git`) is CBK-0460, exit 4.

**The commands.** `tool_common::latest(read, sources, cache)` resolves `latest` for the three sources, used by `tool add` (no cache) and `tool outdated` (24 h cache). `tool add` prints where the version was read (`release v1.3.0 of acme/acme`, `` `v2.10.0` in <url>; 2 entries without a string `version` were skipped ``, `` tag `v1.10.0` of <url> ``). The refusal of an alias now reads "write an exact version, or `latest`". `tool outdated` has no "not checked: source not supported yet" line any more; its output is otherwise unchanged ("latest release X, same as the pin" or "differs from the pin").

**`setup` refuses before writing (V4, J3).** The locking loop of `setup` without `--frozen` is now two passes: every tool to lock is checked first (tofu policy, changed manifest, and the new check of every platform it is about to lock against `codebase_fetch::EXTRACTABLE`, with `unextractable`, moved from `tool_add.rs` to `tool_common.rs` and shared), then locked. All refusals of all tools are reported together, exit 1, no request, nothing installed, both files byte for byte.

**Leftovers (V5).** The J2 test of `tool add` (MIS-0029) also checks an existing `codebase.lock` byte for byte after the refusal. `codebase_fetch::codes::XZ_UNSUPPORTED` is `NOT_EXTRACTABLE` (CBK-0490 unchanged). `docs/fetch.md` names `EXTRACTABLE`, `can_extract` and the new constant, and says `tool add` and `setup` refuse those artifacts; its CBK-0490 line is widened. `docs/cli.md` says `tool add` of a tool already pinned and locked with such an artifact exits 1 (it used to exit 0), and that `setup` makes the check.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 V1 the rule | `cargo nextest run -p codebase-store --lib latest`: six tests of `newest_release` (alphas first, `v`, numeric order, build metadata with and without, equal build-only versions, empty and all-pre-release, template) and two of `read_index` | pass; failed on the stubs of 18f4966 |
| J1 V2 `tool add acme-json@latest` | `cargo nextest run -p codebase --test tool_cli`, `latest_of_a_json_index_is_its_newest_stable_version_without_the_v` (fixture index with an alpha and an rc first, `v`, `+build.7`, two entries without a string version: pins `2.10.0`; lock, contract and one request checked) | pass; failed before (18f4966: CBK-0500) |
| J1 V1/V2 errors | `a_json_index_without_a_stable_version_is_an_error_naming_it` (empty and all pre-release: CBK-0502; an object: CBK-0501; 8 MiB + 1: CBK-0463 naming `MAX_INDEX_BYTES`; each names the URL, nothing written, only the index requested) | pass; failed before |
| J1 `tool outdated` | `outdated_reads_a_json_index` (exit 10 "differs", cached on the second run with one request, exit 0 "same as the pin"); `outdated_with_an_index_without_a_stable_version_says_so` (not checked, CBK-0502, exit 1); `frozen_ci::outdated_says_newer_equal_and_cached` (`acme-b` now checked) | pass; failed before ("not checked") |
| J2 `git-tags` | `-p codebase-vcs`: `lists_the_names_of_the_tags_once_each_from_a_bare_repository`, `names_are_read_from_the_tag_lines_and_peeled_lines_are_not_names`; `-p codebase-store --lib`: three `latest_in_tags` tests (template `bun-v{version}`, no release, error of the listing, offline, cache); `-p codebase --test tool_cli`: `latest_of_git_tags_is_the_newest_stable_tag`, `git_tags_without_a_stable_version_are_an_error_naming_the_repository`, `outdated_reads_git_tags_and_keeps_the_answer` (second run with the repository removed), `outdated_with_unreachable_tags_or_offline_is_an_environment_failure` | pass; failed before (4ed1c08: CBK-0500, "not checked") |
| J3 V4 | `cargo nextest run -p codebase --test setup`, `setup_refuses_a_tool_it_cannot_extract_before_any_download_or_write` (`acme-xz` alone, and after `acme`: exit 1, the two CBK-0490 errors of `tool add`, no lock, contract unchanged, empty store, 0 requests) | pass; failed before (3217777: the lock was written, then "1 of 1 tools not installed" on the extraction) |
| J3 V5 | `tool_cli::an_artifact_setup_cannot_extract_is_refused_with_both_files_unchanged` with an existing lock; the rename; `docs/fetch.md`, `docs/cli.md` | pass (the lock check is a regression guard: it passes on the code before too, as NB-0046 says) |
| J3 the rest | fmt, clippy, `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check` | clean (below) |

"Failed before" was run in this worktree at each tests commit, whose code is the code before the milestone (the commands unchanged, the new store and vcs functions stubs that return nothing), not in a separate scratch worktree: the disk of this container was full at one point (0 MB free; the worktrees of other agents hold about 45 GB), and a second target directory did not fit.

## Tests

- `cargo fmt --all -- --check`: clean. `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked --no-fail-fast`: 1120 run, 1120 passed, 9 skipped (with `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0` and `CARGO_INCREMENTAL=0`, for the disk).
- `cargo deny check`: advisories, bans, licenses, sources ok (the duplicate warnings that were there before). `cargo xtask lint-selftest`: passed. `cargo xtask shop --check`: exit 0. `cargo run -p codebase -- check`: 0 errors, 0 warnings, 1 info.

## Tests changed after their commit, and earlier tests changed

- `tool_cli::latest_of_a_json_index_is_its_newest_stable_version_without_the_v` (18f4966, fixed in dca95b4): the expected contract put `[toolchain.tools]` at the end; `tool add` adds it after `[toolchain]`, as `add-exact.toml` shows. Now built from `add-exact.toml`.
- The J1 tests of `tool_cli` (18f4966, fixed in dca95b4): literal `CBK-05xx` codes replaced by the constants of `codebase_store::codes` and `codebase_fetch::codes` (`codebase-store/tests/codes.rs` forbids another crate to write a code of the store). Same assertions.
- `setup.rs` (3217777, fixed in 340daed): a doc comment named CBK-0490 literally (`codebase-fetch/tests/codes.rs`); now `NOT_EXTRACTABLE`.
- `codebase-fetch/tests/extract.rs` (340daed): `codes::XZ_UNSUPPORTED` renamed, same assertions.
- Earlier tests whose expectation changed with the behaviour, in the tests commits: `tool_cli::an_alias_other_than_latest_is_refused_with_nothing_written` (was `..._of_github_releases_...`; `acme-b@latest` is no longer refused, so it checks `acme-b@lts` instead, and the message ends "or `latest`"; `add-alias-json-index.txt` removed, `add-alias-lts.txt` and `add-alias-range.txt` updated); `frozen_ci::outdated_says_newer_equal_and_cached` (was `..._unsupported_...`; `acme-b` is now checked against an index route, one more request, `outdated-*.txt` updated).

## Decisions where the contract left room

- **Template of `git-tags`.** The manifest format has no `tag` for `git-tags`, and adding one changes `schema/codebase-tool-manifest-1.json`, which is not in `touches` (generated, kept in step by a test). The template is implemented and unit-tested in the store, the command passes `None`, and tags are taken whole. The Bun mission adds the key (NB-0047). Judged a gap of the contract to note, not a stop: no stop condition names it, and J2 holds for the rest.
- **The version rule.** "Exact by the rule of the lock" plus a core of exactly three numbers without leading zeros, because semantic-version precedence is defined for `X.Y.Z` only (`1.2`, `1.2.3.4`, `01.2.3` are not candidates); "no `-` after the core numbers" read literally, so a `-` inside build metadata (`2.0.0+build-1`) excludes the version too; ties between equal build-only versions broken by byte order.
- **Error codes.** No new code (the codes of the store must follow CBK-0493 without a gap, and CBK-0507 onwards are taken): CBK-0501 (index unreadable), CBK-0502 (no release, any source), CBK-0463 (index over the limit, its text naming the constant), CBK-0456 (a `git-tags` URL that is not `https`), CBK-0460 (`git` failed or missing, exit 4), CBK-0457 (offline). `exit_of` unchanged.
- **Caching.** `git-tags` answers are cached as the others (design/05 section 4 says the three sources are cached 24 h), though V3 does not ask for it. `tool add` asks every time, as for GitHub.
- **`tool outdated` wording.** The existing "latest release X, same as the pin" is kept for every source rather than a new "up to date".
- **`setup` checks every tool first.** V4 asks for no download before the refusal; with several tools that means a first pass over all of them, so the tofu and changed-manifest refusals now also come before any download of another tool. All CBK-0490 refusals of all tools are printed.
- **The test transport for git.** `CODEBASE_TEST_GIT_ROOT`, read by debug builds only and only when `CODEBASE_TEST_LOOPBACK` is set, rewrites `https://<host>/<path>` to `file://<root>/<host>/<path>`; that is the only place a `file://` URL reaches `git`.
- **Timeout.** The DEC-0046 helper applies none; none was added (it would change the helper, or need a decision). Said in `docs/cli.md` and NB-0047.
- The count of skipped index entries is printed by `tool add` only (the cache keeps the name, not the count).

## Not done, findings

- NB-0047 (new): the missing `tag` of `git-tags`; no `git` timeout; `registry/tools/README.md` (outside the paths) still says `latest` is not supported for `index.json`; the skipped count not in `outdated`; the `file:///C:/` URL of the Windows tests, checked by CI only.
- Windows and macOS are checked by CI only.
- Nothing set `blocked`.
