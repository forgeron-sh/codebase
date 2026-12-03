# MIS-0040: fix round 1 (coder, condensed by the orchestrator)

Answers review round 1: blocker B1 and the non-blocking N2. Linux only.

B1, the token in `GITHUB_API_URL` was printed. Tests first (bd239dd), both failed on the old code: `a_refused_base_url_does_not_show_the_secret_it_carries` (`crates/codebase-github/tests/client.rs`, nine URLs carrying the canary through `Client::new` and `Client::loopback_for_tests`, error Debug, Display and message hold no canary) and `a_token_in_the_api_url_is_never_printed` (`crates/codebase/tests/check_annotate.rs`, four URLs, exit 1, CBK-0546, canary absent from stdout, stderr and every file, no connection). Fix (a87456a): `parse_base_url` no longer quotes the URL at all (host or path can carry a secret too), `Client::make` scrubs the token from that refusal as a second guard, `docs/ci.md` says so.

N2: `usage_errors_exit_2` now asserts the code on stderr (CBK-0547, CBK-0541), stronger, changed after its commit. `--sarif-category` is checked in `ci_of` (`main.rs`) by `codebase_report::sarif_category`, because clap is built without `error-context` and the parser's message never reached the user.

Left as non-blocking: N1, N3 to N10 and N6.

Checks (Linux): fmt, clippy -D warnings, nextest codebase-github + codebase-report 56 passed, codebase + xtask 529 passed 1 skipped, cargo deny, shop --check. Full workspace suite not rerun (codebase-report unchanged this round).
