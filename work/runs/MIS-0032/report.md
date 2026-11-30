# MIS-0032 report (coder)

Branch `claude/mis-0032-bun`, from the contract at 5d56fb4 (main with MIS-0031 merged, plus the contract commit). Pull request #54 (draft).

## What was built

**The tag template of `git-tags` (B1, J1).** `Versions::GitTags` has an optional `tag: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`, as `signer_workflow` of a provenance). The parser accepts `tag` in `[versions]` of a `git-tags` source and checks it with the rule of the `github-releases` tag (only `{version}` as a placeholder, CBK-0437; no range characters, CBK-0440; a `{version}`, else CBK-0434) and one more check, `read_back_tag`: `{version}` exactly once, else CBK-0434, because the version is read back from each tag through the template. `parse.rs`'s `tag` now returns whether it passed; the `github-releases` path is unchanged (it still accepts two `{version}`: NB-0050). `schema/codebase-tool-manifest-1.json` was regenerated with `cargo run -p codebase-tools --example generate-tool-schema`: one optional property `tag` added to the `git-tags` variant, nothing removed or renamed, so every manifest valid before stays valid (the existing `acme-single` fixture without `tag` still validates). `tool_common::latest` passes `tag.as_deref()` to `latest_in_tags` and `latest_in_tags_cached` (MIS-0031), where `None` was passed; without `tag` the behaviour is unchanged. `docs/tools.md` and `docs/cli.md` say so.

**The Bun manifest (B2, J2).** `registry/tools/bun.toml`: schema 1, `licence = "MIT"`, `bins = ["bun"]`, `[versions] source = "git-tags"`, `url = "https://github.com/oven-sh/bun.git"`, `tag = "bun-v{version}"`; six `[[artifact]]` tables for the eight concrete platforms, every one a zip from `https://github.com/oven-sh/bun/releases/download/bun-v{version}/`, `arch = { arm64 = "aarch64" }` where needed; `[verify] checksums` from `SHASUMS256.txt` of the same release, `format = "sha256sum"`; no `provenance` (NB-0018). x64 takes the `-baseline` assets (below).

**The evidence (B3, J2).** `registry/tools/README.md` has a Bun section: the sources and their dates, the baseline choice and why, the asset and `bin_path` of each platform, the lines of `SHASUMS256.txt` of 1.4.5 and 1.3.14, what the archives hold, what is checked and what is not. Its Node section no longer says that `latest` cannot be resolved from `index.json` (NB-0048): it says `tool add node@latest` resolves the newest release of the index, not the newest LTS. The offline test `crates/codebase/tests/registry.rs` was made generic over the tool (a table, a manifest, a checksum fixture) and runs the four Node checks for Bun too, against `tests/expect/registry/bun-1.4.5.txt` (written by hand from the README) and `tests/fixtures/registry/bun-v1.4.5-SHASUMS256.txt` (the real file, 3431 bytes, no newline after the last line). `docs/tools.md` names `bun.toml` and `bun_real.rs`.

**The real downloads (B4, J3).** `crates/codebase/tests/bun_real.rs`, skipped with a message unless `CODEBASE_NETWORK_TESTS=1`, two tests, each in its own temporary repository and `CODEBASE_HOME` under `CARGO_TARGET_TMPDIR`:

- `latest_of_bun_is_its_newest_bun_v_tag`: `tool add bun@latest` with a contract that lists one platform (`linux-x64-gnu`, so one zip of about 50 MB is downloaded, not eight: the point is the version); the first line must be ``bun: `latest` is X (tag `bun-vX` of https://github.com/oven-sh/bun.git)``, `X` three numbers at least `1.4.5` (so never `0.1.1`), and `codebase.toml` pins `bun = "X"`.
- `bun_installs_and_runs_from_the_real_downloads`: `tool add bun@1.4.5` for the eight platforms (each lock entry `checksums:sha256sum`, URL under the release), `setup`, `exec -- bun --version` = `1.4.5`, `exec -- bun -e` printing an `execPath` inside the store, `exec --strict -- bun -e "console.log(crypto.randomUUID())"` printing a UUID, `exec --strict` printing an `execPath` inside the store, a `codebase run` task (`packages/a`, strict environment) running `bun -e` that prints a UUID, and `setup --frozen --offline` with `HTTPS_PROXY` at a closed loopback port and the kept downloads unchanged.

`.github/workflows/tools-real.yml` has a `bun` job, the same steps as the `node` job, on the same three runners; its path filter also lists `crates/codebase/tests/bun_real.rs` (`registry/**`, which holds `bun.toml`, was already there). A separate job rather than a step of `node`: a failure of one tool does not hide the other, and the existing check names (`node (...)`) do not change.

## Sources read (2026-11-30)

Reached: `git ls-remote --tags --refs https://github.com/oven-sh/bun` (268 tags, newest release `bun-v1.4.5`); `https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/SHASUMS256.txt` and `.../bun-v1.3.14/SHASUMS256.txt`; the 24 zips listed in the README (12 per version), each `sha256sum -c` OK; `https://bun.com/docs/installation` and `https://raw.githubusercontent.com/oven-sh/bun/main/docs/installation.mdx` (same text); `https://bun.com/blog/bun-v1.4.0` (published 2026-08-20) and `https://bun.com/blog/bun-v1.4.5` (published 2026-11-19); `https://raw.githubusercontent.com/oven-sh/bun/bun-v1.4.5/LICENSE.md`. Not used: `api.github.com` and `/releases/latest` (403 from this environment). Downloads were made in a `mktemp -d` directory outside the repository; the archives were deleted after the evidence was written.

The orchestrator's facts were all confirmed: newest tag `bun-v1.4.5`; the assets it listed, besides `-profile`, FreeBSD and Android; `SHASUMS256.txt.asc` named by the release; `bun-linux-x64.zip` holds `bun-linux-x64/bun` and matches its line.

## Milestones and checks

| Milestone | Check | Result |
| --- | --- | --- |
| J1 the bare repository of B1 gives `1.4.5` with the template | `-p codebase --test tool_cli`: `latest_of_git_tags_reads_the_tags_through_the_template` (tags `v0.1.1`, `canary`, `bun-build-8`, `bun-v1.4.4`, `bun-v1.4.5`, `bun-v1.5.0-canary.1`, lightweight and annotated; `acme-bun` pins `1.4.5` with its lock) | pass; failed before (aa34a4a: CBK-0430, unknown key `tag`) |
| J1 MIS-0031 behaviour without the template | same test: `acme-git` (no `tag`) on the same repository gives `0.1.1` from `v0.1.1`; the MIS-0031 tests of `tool_cli` unchanged; `-p codebase-store`: `the_bun_template_skips_the_other_tags_of_the_repository` | pass |
| J1 `tool outdated` compares against it | `outdated_reads_git_tags_through_the_template` (pin 1.4.4: exit 10, "latest release 1.4.5, differs"; pin 1.4.5: exit 0, cached answer) | pass; failed before (aa34a4a) |
| J1 bad templates refused | `-p codebase-tools`: fixtures `git-tag-no-version` and `git-tag-two-versions` (CBK-0434 at `versions.tag`, line 10, rendered text in `tests/expect/tools/`); `the_tag_of_git_tags_is_checked` (four accepted, six refused: no `{version}`, two, `{os}`, `{nope}`, `^`, `>=`) | pass; failed before (accepted, or unknown key) |
| J1 schema regenerated, a manifest without `tag` still valid | `-p codebase-tools --test schema`: committed schema equals the generated one; every valid fixture (`acme-single` without `tag`, `acme-tagged` with it) validates | pass; failed before (`acme-tagged` refused by the schema: the key is refused) |
| J2 manifest and table | `-p codebase --test registry`: `every_manifest_of_the_registry_parses`, `bun_gives_the_hand_written_url_archive_and_bin_path_of_each_platform`, `bun_lists_its_versions_from_its_bun_v_tags_and_verifies_with_shasums256`, `the_checksum_file_of_bun_1_4_5_has_one_line_per_artifact_with_the_table_digest`, `the_reader_of_codebase_fetch_finds_the_bun_table_digest_of_each_platform` | pass; failed before (72aa2d0: no `bun.toml`), except the checksum-file test, which reads only the fixture and the table |
| J3 real downloads | `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test bun_real` | CI `tools-real`: see "Runs of CI"; locally see "Not done" |
| J3 the rest | fmt, clippy, `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `codebase check` | clean (below) |

"Failed before" was run in this worktree at each tests commit, whose code is the code before the milestone. J1 and J2 are new features, not fixes; no check of this mission guards a bug fix.

## Decisions where the contract left room

- **Baseline on x64: yes.** Bun's installation docs (`https://bun.com/docs/installation`, read 2026-11-30) say Bun ships one x64 binary that targets Nehalem (SSE4.2) and picks AVX2/AVX-512 at runtime, the `-baseline` assets being aliases of it; the 1.4.0 release notes (`https://bun.com/blog/bun-v1.4.0`, 2026-08-20) say the `-march=haswell` build is gone from 1.4.0 and the `-baseline` URLs "contain the same binary". The archives agree for 1.4.5 (the `bun` of each non-baseline x64 zip has the SHA-256 of the baseline one). So for 1.4.x the primary source does say the non-baseline asset runs on every x64 CPU Bun supports, which is the contract's exception. But a manifest serves every version a repository may pin, and in 1.3.14 the Linux and Windows non-baseline binaries differ from the baseline ones (the Haswell build, which needs AVX2). The most conservative choice that works cleanly at every version is the `-baseline` asset; if Bun stops publishing the aliases, `tool add` of a new version fails on a missing download rather than installing a binary that crashes on an older CPU. Recorded in the README.
- **Two `{version}` refused for `git-tags` only.** The contract says "exactly one `{version}` (the same rule as `github-releases`' tag)", but the `github-releases` tag accepts two today. Refusing two there too would make a manifest valid before invalid; the check was added for `git-tags` only, with the existing code CBK-0434, and the asymmetry is NB-0050.
- **`latest` at least 1.4.5.** B4 says "a `1.x.y` at least the version of B3". The test asserts three numbers at least `1.4.5` (which excludes `0.1.1`), not a major version of 1: a Bun 2.0 must not fail the test.
- **One platform for the `latest` step.** The contract asks `tool add bun@latest` then `tool add bun@1.4.5` for every platform. The first runs in its own repository whose contract lists only `linux-x64-gnu`, so it downloads one zip instead of eight (about 50 MB instead of 390 MB per runner).
- **Homepage** `https://bun.com/` (the site of the docs and release notes). **Licence** `MIT`, Bun's own (below, and NB-0050).
- **`linux-x64` and `linux-arm64` ("either libc") not listed,** as for Node: the glibc and musl builds are separate zips.

## Tests

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo nextest run --workspace --locked`: 1133 run, 1133 passed, 9 skipped (the skips include `node_real` and `bun_real` without the variable).
- `cargo deny check`: advisories, bans, licenses, sources ok (with the existing "unmatched wrapper" warning). `cargo xtask lint-selftest`: passed. `cargo xtask shop --check`: exit 0. `cargo run -p codebase -- check`: 0 errors, 0 warnings, 1 info.
- `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test node_real` locally: pass (34.8 s), so the change of `registry.rs` and the new key left Node as it was.

## Tests changed after their commit

- `crates/codebase/tests/registry.rs` (72aa2d0, fixed in the J3 tests commit cc94d51): the `panic!` of the table comparison, which moved from a `#[test]` function into the shared helper `gives_the_table`, tripped clippy's `panic` lint (allowed in test functions only); it returns an error with the same message instead. Same assertion.

## Not done, findings

- **J3 locally: partly.** `latest_of_bun_is_its_newest_bun_v_tag` resolved `latest` locally (``bun: `latest` is 1.4.5 (tag `bun-v1.4.5` of https://github.com/oven-sh/bun.git)``), then both tests failed on the first download with CBK-0460 "invalid peer certificate: UnknownIssuer": this environment's proxy re-signs `github.com` and `release-assets.githubusercontent.com` with its own CA (`nodejs.org` is not re-signed, which is why `node_real` passes here), and Codebase trusts the built-in Web PKI roots only, with no custom CA bundle. Not worked around (TLS verification is never disabled). The `bun_real` downloads are proved by CI only (NB-0050). The 1.4.5 and 1.3.14 `linux-x64-baseline` binaries were run by hand on this machine (`--version`).
- **Licence (for the owner).** `LICENSE.md` says "Bun itself is MIT-licensed", and that the binary statically links JavaScriptCore/WebKit (LGPL-2) and tinycc (LGPL v2.1). The manifest names Bun's own licence, as `node.toml` does for Node; whether the rule "no GPL, AGPL or LGPL tool" should reach the libraries a runtime links is NB-0050. The mission's stop conditions do not name it, and DEC-0018 names Bun as owned, so it was not a stop.
- NB-0050 (new; NB-0049 was the highest on the branch): the licence question; the `github-releases` tag accepting two `{version}`; the stale help of `tool add` in `crates/codebase/src/main.rs` ("`latest` for a tool whose versions come from GitHub releases", outside the paths); no custom CA bundle.
- Unverified: that the binaries of `darwin-x64`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl` and `windows-arm64` run (listed and checked, not run; no CI runner).
- Nothing set `blocked`.

## Runs of CI

At 5fd4d25 (the code of every milestone; the commit after it changes only this report and the mission file), every check run passed:

| Job | Linux | macOS | Windows |
| --- | --- | --- | --- |
| `check` (ci) | success, 142079202977 | success, 142079203136 | success, 142079202731 |
| `node` (tools-real) | success, 142079202827 | success, 142079202970 | success, 142079202867 |
| `bun` (tools-real) | success, 142079203046: `bun_real` 2 of 2 (28.2 s) | success, 142079202404: 2 of 2 (13.9 s) | success, 142079202937: 2 of 2 (29.1 s) |

`exec --strict -- bun` needed nothing more on Windows: the allowlist of MIS-0030 is enough for Bun.
