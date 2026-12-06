# MIS-0032 review (reviewer, light lane)

Branch `claude/mis-0032-bun` at e15d45e (PR #54). Reviewed on 2026-11-30.

## Verdict: not valid

One blocking finding: one sentence of the evidence must be fixed. The code, the manifest and the checks are sound.

### Blocking

- **B-1 `registry/tools/README.md:159` claims a run that did not happen.** The line says "Run from the real downloads by `bun_real` (Linux x64 glibc on the coder's machine and in CI, ...)". On the coder's machine `bun_real` stopped at the first download. The report says so ("both tests failed on the first download with CBK-0460"), and the reviewer got the same failure (below). Only two things worked locally: `tool add bun@latest` resolved, and `bun-linux-x64-baseline/bun --version` was run by hand (line 99). B3 requires "anything not checked written as unverified", so the J2 evidence calls something checked that was not. Fix: say that `bun_real` ran in CI only (Linux x64 glibc, macOS arm64, Windows x64), and that locally only `latest` resolved because of the TLS proxy (NB-0050).

## Command results

| Command | Result |
| --- | --- |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run --workspace --locked` | 1133 run, 1133 passed (1 slow), 9 skipped; exit 0 |
| `cargo xtask shop --check` | exit 0 |
| `CODEBASE_NETWORK_TESTS=1 cargo nextest run -p codebase --test bun_real --locked` (local) | 2 run, 0 passed, 2 failed. `latest` resolved (``bun: `latest` is 1.4.5 (tag `bun-v1.4.5` of https://github.com/oven-sh/bun.git)``), then CBK-0460 "invalid peer certificate: UnknownIssuer" on the first `github.com` download, as the coder reported. TLS verification was not worked around. |
| CI check runs at 5fd4d25 and e15d45e (`gh api .../check-runs`) | every `check`, `node` and `bun` job `success` on Linux, macOS and Windows |
| CI logs of `bun` jobs 142079203046 (Linux), 142079202404 (macOS), 142079202937 (Windows) | each shows `CODEBASE_NETWORK_TESTS: 1`, `START`/`PASS` for both tests and "2 tests run: 2 passed, 0 skipped" (28.2 s, 13.9 s, 29.1 s), with no "skipped:" line from the test's own skip message. The tests ran; they were not skipped. |

`cargo deny check` and `cargo xtask lint-selftest` were not run locally: the `check` job runs both, and it is green.

## Milestones

| Line | Covering check (read) | Holds |
| --- | --- | --- |
| J1 the B1 bare repository gives `1.4.5` with the template | `tool_cli::latest_of_git_tags_reads_the_tags_through_the_template` (the six tags of B1, lightweight and annotated; exact first line and lock) and the `codebase-store` test `the_bun_template_skips_the_other_tags_of_the_repository` | yes |
| J1 MIS-0031 behaviour without it | same test: `acme-git` without `tag` gives `0.1.1`; unit test `newest(&tags, None)` | yes |
| J1 `tool outdated` compares against it | `tool_cli::outdated_reads_git_tags_through_the_template` (pin 1.4.4: exit 10; pin 1.4.5: exit 0) | yes |
| J1 bad templates refused | the `codebase-tools` fixtures `git-tag-no-version` and `git-tag-two-versions` (CBK-0434, rendered output) and `the_tag_of_git_tags_is_checked` | yes |
| J1 schema regenerated, a manifest without `tag` still valid | `codebase-tools --test schema`: the committed schema equals the generated one, and `acme-single` (without `tag`) and `acme-tagged` (with it) both validate. The schema diff only adds `tag` to the `git-tags` variant; `github-releases` is unchanged | yes |
| J2 `bun.toml` as B2 | `registry::bun_gives_the_hand_written_url_archive_and_bin_path_of_each_platform`, `bun_lists_its_versions_from_its_bun_v_tags_and_verifies_with_shasums256` and `every_manifest_of_the_registry_parses`; also the reviewer's comparison with the primary source (below) | yes |
| J2 README as B3 | read; see B-1 | no (B-1) |
| J2 table and fixture `SHASUMS256.txt` | `the_checksum_file_of_bun_1_4_5_has_one_line_per_artifact_with_the_table_digest` and `the_reader_of_codebase_fetch_finds_the_bun_table_digest_of_each_platform` | yes |
| J3 `bun_real` on three systems in `tools-real` | the jobs above. The test asserts every step of B4: `latest` >= 1.4.5 with its exact line; eight lock entries `checksums:sha256sum`; `--version` = 1.4.5; `execPath` in the store; a UUID under `--strict`; the `codebase run` task; `setup --frozen --offline` behind a closed proxy, with the downloads unchanged | yes |
| J3 `bun_real` locally on Linux | fails at the first download (CBK-0460, caused by the environment's re-signing proxy, outside the touches) | not met locally. The Linux CI runner proves the Linux leg. Not counted as blocking: the cause is the environment, not the code, and the orchestrator knew of it in advance. The owner has to accept it. |
| J3 workspace, clippy, deny, lint-selftest, shop | above | yes |

## What I tried to break

**1. The tag template (B1).** I ran the debug build's `codebase tool outdated` against local bare repositories (`CODEBASE_TEST_GIT_ROOT`), all in a `mktemp -d` directory that was deleted afterwards. Results:

| Template | Tags | Answer |
| --- | --- | --- |
| `bun-v{version}` | `bun-v1.4.5` | 1.4.5 |
| `bun-v{version}` | `bun-v1.4.5-canary` | CBK-0502, no release |
| `bun-v{version}` | `bun-v01.4.5` | CBK-0502 (leading zero refused) |
| `bun-v{version}` | `bun-vv1.4.5` | **1.4.5** (see N-1) |
| `bun-v{version}` | `bun-v1.4.5`, `bun-vv9.9.9` | **9.9.9** (see N-1) |
| `bun-v{version}` | `xbun-v1.4.5` | CBK-0502 |
| `bun-v{version}` | `bun-v1.4.5x` | CBK-0502 |
| `bun-v{version}` | `bun-v` (prefix only) | CBK-0502 |
| `bun-v{version}` | `bun-v1.4`, `bun-v1.4.5.6`, `bun-v1.4.5+b1` | `1.4.5+b1` (documented: build metadata is allowed) |
| `a.b-{version}` | `axb-2.0.0`, `a.b-1.0.0` | 1.0.0 (`.` is literal: matching strips a prefix and a suffix, with no regex) |
| `a*{version}` | `a1.0.0` | CBK-0440 at `versions.tag`, manifest refused |
| `x+{version}` | `x+1.0.0`, `xx2.0.0` | 1.0.0 (`+` is literal) |
| `{version}-rel` | `1.2.3-rel`, `3.0.0` | 1.2.3 (`{version}` at the start; the bare tag does not come from the template) |
| `{version}-rel` | `v2.0.0-rel` | 2.0.0 |
| `{version}` | `v1.0.0`, `2.0.0-rc1`, `1.5.0` | 1.5.0 |
| `rel-{version}-{version}` | (any) | CBK-0434 "more than once" |
| `rel` | (any) | CBK-0434 "no `{version}`" |
| `rel-{os}-{version}` | (any) | CBK-0437 |
| none | `v0.1.1`, `bun-v1.4.5` | 0.1.1 (MIS-0031 behaviour) |
| `bun-v{version}` | the six tags of B1 | 1.4.5 |

Nothing broke the B1 contract. The one surprise, N-1, follows the rule documented in MIS-0031 (`docs/tools.md:70`: the template is applied first, then a leading `v` is removed).

Schema: the diff of `schema/codebase-tool-manifest-1.json` adds one optional property, `tag` (`string` or `null`), to the `git-tags` variant only. Nothing was removed or renamed, and the `github-releases` `tag` is untouched. The schema test validates one manifest without `tag` (`acme-single`) and one with it (`acme-tagged`).

**2. The manifest against the primary source (B2, B3).** On 2026-11-30 I downloaded the following to a `mktemp -d` directory, deleted afterwards:

- `https://github.com/oven-sh/bun/releases/download/bun-v1.4.5/SHASUMS256.txt`: byte-identical to `tests/fixtures/registry/bun-v1.4.5-SHASUMS256.txt` (3431 bytes, `cmp` equal). For each of the eight rows of `tests/expect/registry/bun-1.4.5.txt`, the digest matches its asset's line (8 of 8), and the README's 1.4.5 lines agree.
- Three real zips, each `sha256sum -c` OK:
  - `bun-linux-x64-baseline.zip` holds `bun-linux-x64-baseline/bun`; `--version` printed `1.4.5` here.
  - `bun-windows-aarch64.zip` holds `bun-windows-aarch64/bun.exe`.
  - `bun-linux-aarch64-musl.zip` holds `bun-linux-aarch64-musl/bun`.

These paths match the `bin_path` of `bun.toml` and the table. The release has every asset B2 names, and no `-profile`, FreeBSD or Android asset is used. Two things I did not re-check myself: the 1.3.14 lines, and the claim that the baseline and non-baseline binaries are identical in 1.4.5.

## Licence (point 3)

The rule "No GPL, AGPL or LGPL dependency" (`AGENTS.md:24`, `work/README.md:71`) is about Codebase's own dependencies. `DEC-0004` gives it as a consequence of Codebase being one static Rust binary, and says it is "enforced by `cargo deny`, see `deny.toml`". DEC-0030 covers the licence of Codebase itself and of its service, and says nothing about third-party tools. Bun is not a dependency of Codebase: Codebase does not link, bundle or redistribute it, and a user's repository downloads it from Bun's own GitHub releases through a manifest. So the AGENTS rule is not broken.

The separate product rule is in the "Licence" section of `docs/tools.md`: a manifest whose `licence` has a GPL, AGPL or LGPL identifier is refused (CBK-0427). `bun.toml` says `licence = "MIT"`. That matches Bun's `LICENSE.md` ("Bun itself is MIT-licensed") and is what `node.toml` does for Node. The README (line 100) records honestly that the binary statically links LGPL parts (JavaScriptCore/WebKit, tinycc). Two policy questions remain for the owner, both already raised in NB-0050: should a manifest's `licence` describe the whole binary, and should the product then refuse Bun? Not blocking.

## Process checks

- Tests came before code: aa34a4a (J1 tests) before 9ad9d85; 72aa2d0 (J2 tests) before ebd34b5; cc94d51 (J3 test) before 502af90 (CI).
- One test was changed after its commit: `crates/codebase/tests/registry.rs` (72aa2d0, changed in cc94d51). A `panic!` became a returned error with the same message, so the assertion is the same, and the report names the change. The 72aa2d0 refactor keeps all four Node checks: same table, same fixture, same assertions, and the Node archive check is still there.
- Touches: every changed file is inside `touches`, apart from `work/` (the mission's status and Log, the report, NB-0050). The mission contract itself was not edited, only its `status` and Log. No decision was edited.
- No dependency added (`Cargo.toml` and `Cargo.lock` untouched). `examples/` untouched. No secret in the diff.

## Notebook candidates

- **N-1: a doubled `v` passes the template.** With `tag = "bun-v{version}"`, a tag `bun-vv9.9.9` is read as `9.9.9` and wins over `bun-v1.4.5`, because the leading `v` is removed after the template is applied (`crates/codebase-store/src/latest.rs:72`). `tool add` would pin `9.9.9`, whose download (`bun-v9.9.9`) then fails, so nothing wrong gets installed, but `tool outdated` would report `9.9.9`. With a template, the template already says where the version starts, so removing one more `v` could be limited to sources without a template. This is the documented MIS-0031 rule, not a defect of this mission.
- **The J3 line "passes locally on Linux" cannot hold in the agents' environment** while Codebase has no custom CA bundle (NB-0050). A future contract that requires a local network run should say "or in CI", or depend on `SSL_CERT_FILE` support.
- NB-0050 already holds the rest: the licence question, two `{version}` in a `github-releases` tag, and the stale `tool add` help.
