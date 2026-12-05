# MIS-0040: report of the coder (condensed by the orchestrator)

Built (Linux only, 12 commits after c495c8a, tests before code per milestone):
- J1 `crates/codebase-report/src/sarif.rs`: `automationDetails.id` (`<category>/`, default `codebase/check/`), `partialFingerprints` with `codebaseFinding/v1` only (never `primaryLocationLineHash`, owner decision 2026-12-03), limits 25,000 results and 10,000,000 bytes, drops by severity then report order, drop line CBK-0540, category CBK-0541. `formats__sarif.snap` changes only by the two added fields.
- J2 `checks.rs`: Checks API payloads in batches of 50, line 1 when a finding has no line, path-less findings in the summary, cuts marked, conclusion; golden `tests/expect/ci/checks-sample.json`.
- J3 new crate `codebase-github` (ureq): redacted `Token`, https only, no redirect, one retry (429, rate-limit 403, 5xx, connection), token scrubbed from every message, codes CBK-0542..0547; `deny.toml` bans and 3 lint-selftest cases.
- J4 `codebase check --annotate github` and `--sarif-category` (`annotate.rs`, `check.rs`, `main.rs`); the exit code never changes; fallback prints workflow commands on stdout; usage errors exit 2.
- J5 `docs/ci.md`, `docs/cli.md` section, `design/11` line.

Checks (Linux): full suite 1382 passed, 10 skipped; clippy, fmt, `cargo deny`, `shop --check` clean. S4 not redone (`research/github-reporting-limits.md`).

Deviations to judge: (1) a SARIF file too large with indentation is written compact before any result is dropped (a file within the limit keeps today's bytes); (2) the 25,001-finding J4 fixture hits the byte limit first, so that test was rewritten after its commit (the exact 25,000 line is asserted in `sarif_limits`); (3) `crates/codebase-report/tests/checks.rs` changed after its commit (`from_ref`, no assertion changed); (4) `check::Ci` and `run_ci` added instead of fields on `Options` because `pending.rs` and `update.rs` are outside `touches`. Messages cut at 64,000 bytes, titles 255 chars, summary 65,535; `X-GitHub-Api-Version: 2026-03-10`; a `pull_request` event with no head sha falls back (CBK-0542), never uses the merge commit.

Not verified: CI, macOS, Windows.
