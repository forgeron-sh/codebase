# MIS-0044 report (coder, condensed by the orchestrator)

Light lane, risk T1, base 102a6b0. Commits: aa74e48 (tests), daa7b16 (feature), 53f9df3 (status review, NB-0080, NB-0081).

## Built
- README of `base`: centred logo, centred h1, one-sentence description, badge row (GitHub Actions CI when `ci_provider` is github, Rust version with the `rust` layer, licence; static shields.io badges, no read of the repository), three links, a layout table, a status line, the licence. Only `<p align="center">` and `<h1 align="center">`, an `<img>` with width and height, no script.
- `docs/assets/logo.svg` always seeded: the initials of the project in white on a rounded blue square, with a `<title>`.
- Questions: `description` (asked), `github_org` (asked, default placeholder `your-org`), `logo` (not asked). `owner` is no longer asked (default `@<github_org>/maintainers`) because `codebase new` asks at most six questions (CBK-0410). `licence` gains `Proprietary` (a short "All rights reserved" LICENSE naming `github_org` and the year). The `rust` layer adds one hidden question `rust_toolchain` (1.93.0); a test fails if it differs from `rust-toolchain.toml`.
- `SECURITY.md`: the answer `github` to `security_contact` selects private vulnerability reporting of `github.com/<github_org>/<project_name>`; any other answer is printed as the contact; the placeholder stays `security@example.invalid`. `CONTRIBUTING.md` 32 to 17 lines. `SUPPORT.md`, `CODE_OF_CONDUCT.md` and `.github/` templates unchanged.

## Checks (all in `xtask/tests/socle.rs`, 8 tests, all fail before daa7b16)
README front door and `codebase check --strict`; Proprietary licence (text, holder, badge, no Apache or MIT text outside deny.toml); no Rust badge without the rust layer; empty logo answer; into-existing keeps README, LICENSE (with a CR) and `check.yml` byte for byte and creates the missing socle; SECURITY contact; CONTRIBUTING short; toolchain answer equals the toolchain file. Screenshots: `readme-light.png`, `readme-dark.png` (GFM render with marked and github-markdown-css; the CI badge is broken there because `github.com/acme/demo-rust` does not exist). Workspace: 1,392 tests passed, fmt and clippy clean, `cargo xtask shop` diff committed.

## Outside `touches` and tests changed after their commit
- Root `codebase.lock` re-pinned (`codebase lock`); MIS-0043 changes the same lines, re-pin on merge.
- `crates/codebase/tests/layers_new.rs`: the determinism test swapped the word `two` for `one`; the logo carries the initials, so it now also swaps `>T</text>` for `>O</text>`. Everything else compared as before.
- `tests/fixtures/update/shop-v2/files/layers/base/layer.toml` regenerated; its `ci_timeout` question became `ask = false`.
- `xtask/tests/socle.rs` after aa74e48: link check changed from Markdown `(docs/)` to `href="docs/"`.

## Not done
Real security contact (placeholder kept). `cargo deny` fails on a proprietary Rust repository (`unlicensed` on the workspace's own crates); one line `[licenses.private] ignore = true` in `layers/rust/files/deny.toml` fixes it, left for MIS-0043 (NB-0080). The README was not rendered on github.com itself.
