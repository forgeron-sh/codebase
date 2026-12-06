# MIS-0040: review, round 1 (full lane)

Reviewer: fresh session, `work/prompts/reviewer-full.md`. Reviewed: the 12 commits `c495c8a..ef3de3a` on `claude/optimistic-ptolemy-frzxhv`. Linux only; CI not triggered, macOS and Windows not run (as the launch says). Scratch build directories and the attack crate were outside the repository (`$SCRATCH/target-r40`, `$SCRATCH/attack40`, one target per replayed worktree).

## Verdict: not valid, one blocker

- **B1. The token is printed when `GITHUB_API_URL` carries it.** `crates/codebase-github/src/lib.rs:147-157` (`parse_base_url`): the refusal message quotes the whole URL (`text.escape_default()`), credentials and query included, and nothing scrubs it. `crates/codebase/src/annotate.rs:66-89` turns it into the `CBK-0546` fallback line on standard error. Reproduced with the debug binary and `GITHUB_TOKEN=<canary>`:
  - `GITHUB_API_URL=https://x-access-token:<canary>@ghe.example/api/v3` → stderr `codebase: warning[CBK-0546]: ... `https://x-access-token:codebase-canary-token-not-a-secret-7f3a@ghe.example/api/v3` cannot be the base URL ...`
  - `https://ghe.example/api/v3?access_token=<canary>` and `http://<canary>@ghe.example`: the same, the canary on stderr.

  The contract says the token "is never written to ... an error" and J3 says "every message never contain[s] the canary"; `docs/ci.md` repeats it. The refusal of a URL with credentials exists precisely for this case, and it echoes the credential it refuses. Writing the token into the API URL is the classic way people wire a token for GHES, so the input is not far-fetched; inside Actions the log masks `GITHUB_TOKEN`, outside it (or for another secret in the URL) nothing does. The J3 test (`client.rs:487-522`) never puts the canary in the URL, which is why it passes. Fix: quote the URL without its userinfo, query and fragment (or not at all), and scrub the token from the message (the token is already in `make`); add the three URLs above, with the canary, to the J3 test and one to J4.

Everything else holds; the non-blocking findings are at the end.

## Commands (Linux, sha ef3de3a)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run -p codebase-report --test sarif_limits --test formats --test checks` | 32 passed |
| `cargo nextest run -p codebase-github` | 19 passed (18 `client`, 1 `codes`) |
| `cargo nextest run -p codebase --test check_annotate --test check_formats` | 13 passed (15 s) |
| `cargo nextest run --workspace --locked` | 1382 run: 1382 passed, 10 skipped, exit 0 (after a rerun: an earlier attempt stopped on a full disk, not on a test) |
| CI (`ci` on the three systems, `gate`) | not run: the launch forbids triggering it. The merge rule still needs it (J5 last item). |

The mission names no differential or concurrency test, so step 5 of the full prompt has nothing to repeat; the J3 client tests were run 5 times in a row instead: 18 of 18 passed each time, no flake.

## Milestones

| Id | Check that makes it true | Holds? |
| --- | --- | --- |
| S4 | `research/github-reporting-limits.md` F1–F10 with URL, quotation, access date 2026-12-03; Log line of 2026-12-03 (S4 failed on F6, owner option 2, resumed) | yes (not redone, as the Log says) |
| J1 | `sarif_limits`: `the_category_*`, `a_category_is_checked`, `a_fingerprint_*`, `two_identical_findings_in_one_file_get_two_fingerprints`, `past_25000_results_the_errors_are_kept_first` (25,001 → 25,000, dropped 1, errors first), `past_10000000_bytes_the_file_is_cut_to_the_limit`, `the_same_findings_give_the_same_bytes`; `formats::the_sarif_output_validates_against_the_official_schema`; only `formats__sarif.snap` changed (two added fields, diff checked), `formats__text/json/github` untouched | yes |
| J2 | `checks`: `annotations_go_in_batches_of_at_most_50_in_report_order` (0/1/50/51/120), `levels_and_lines`, `findings_without_a_path_are_in_the_summary_only`, `a_70000_character_message_is_cut_to_the_limit_with_the_marker`, `conclusions`, `the_payloads_of_the_sample_are_the_golden_ones` (`tests/expect/ci/checks-sample.json`) | yes |
| J3 | `codebase-github/tests/client.rs`, 18 tests, each item of the line has one (POST then PATCHes, headers of F9, 403/404 no PATCH, 429 retry-after 1, second 429, 500→201, 500×2, 301 not followed with the Location server untouched, refused connection, constructor refusals, `Debug`/messages with an echoing server) | **no: B1** ("every message never contain the canary" is false for a canary in `GITHUB_API_URL`) |
| J4 | `check_annotate`: `a_pull_request_is_annotated_on_its_head_commit` (both fixtures, exit codes equal, head sha not merge sha, canary scan of stdout/stderr/files), `a_token_that_cannot_write_gives_workflow_commands_on_stdout`, `without_a_token_nothing_is_sent`, `usage_errors_exit_2`, `past_25000_findings_the_sarif_drop_is_said_and_the_exit_code_kept` | yes, with N2 (the usage test cannot fail) |
| J5 | fmt, clippy, suite above; `deny.toml` (`ureq` wrappers, `codebase-github` ban) with 3 `BAN_CASES` in `xtask/src/selftest.rs`; `docs/ci.md`, `docs/cli.md`, `design/11` line | yes on Linux except CI; the `git grep api.github.com` line is literally false (N6) |

## What I tried to break (from `$SCRATCH/attack40`, path dependencies on the three crates, and a Python driver of the real debug and release binaries)

Token leakage
- Server answering 403 with the canary in the body `message`, in a header, in the reason phrase, JSON-escaped (`-`) and with an ANSI escape: `Debug` of `Posting` and `Client` and the reason hold no canary and no 20-character prefix of it; the reason reads `bad *** \u{1b}[31m *** xxxxxxxxxx`. Held.
- Token with `\r\nX-Injected: yes`, and with a DEL inside: `http: failed to parse header value`, no request sent, no injected header, no canary. Held.
- Binary, 28 runs (403 echoing the canary in body and header, 404, 500×2, 301, 201 then 422, refused connection; violating and conforming; with and without `--strict`): the canary is in no stdout, no stderr, and no file under the repositories, the event directories and `CODEBASE_HOME`. Held.
- Canary in `GITHUB_API_URL` (userinfo, query, `http://`): printed on stderr. **B1.**

Redirects and URLs
- 301, 302, 303, 307, 308 with `Location` to a second loopback server: one request, no retry, the second server receives nothing, CBK-0544. Held.
- `Client::new` accepted: `https://api.github.com[/]`, `https://ghe.example/api/v3/`, `https://127.0.0.1`, `https://169.254.169.254`, `https://localhost:8443`, `https://...`, `https://xn--pi-dla.github.com`, `https://api.github.com//repos`. Refused (CBK-0546): `http://`, `HTTPS://`, userinfo, `host@evil`, `evil\@host`, `%2f@`, query, fragment, `..`, `%2e%2e`, port 0/99999/empty, `https://`, IPv6 `[::1]`, Cyrillic host, newline, leading space. SSRF through `GITHUB_API_URL` is possible to any HTTPS host, loopback and link-local included: by design (GHES), and whoever sets that variable already holds the token. Not a finding.

Debug-only loopback route
- Release binary (`cargo build --release -p codebase`) with `CODEBASE_TEST_LOOPBACK=<p2>` and `GITHUB_API_URL=https://127.0.0.1:<p1>`: `<p2>` received nothing; `<p1>` received a TLS ClientHello (`16 03 01`), no clear text, no canary; fallback CBK-0544, exit 1 as without the flag. The debug binary with the same variables sent its two requests to `<p2>`. Held. The release build compiles without a new warning (the one warning is the existing `tool_common.rs:418`).
- Release binary with `HTTPS_PROXY=http://127.0.0.1:<p3>`: `<p3>` got `CONNECT api.github.com:443`, no canary in clear. So `https_only` does not stop a proxied runner. Held.

Fork and `pull_request_target`
- `pull_request_target` event file with a head sha: the check run names the head sha, not `GITHUB_SHA`. `pull_request` with no head sha, an uppercase sha, a 39-digit sha: CBK-0542, no request, fallback. `push`: `GITHUB_SHA`. Empty `GITHUB_TOKEN`, `GITHUB_REPOSITORY=../x`, `http://` base URL: no request. Held. The fork case is the API's 403/404, already covered. Delegated tools run with `env_clear()` (`codebase-rules/src/delegate.rs:454`), so `--delegates` under `pull_request_target` does not hand them the token.

Rate limits
- 403 + `x-ratelimit-remaining: 0` + reset in 30 s: one sleep of 30 s, then posted. Reset in the past: sleep 1 s. 429 without header, with `retry-after: 61`, with an HTTP-date: no retry, CBK-0544. `retry-after: " 5 "`: 5 s. 403 secondary limit without header: no retry, CBK-0544 (not CBK-0543). 403 "not accessible", 404: CBK-0543, one request. 422: CBK-0544. Held. A server that accepts and never answers: 123 s for one request (60 s global timeout, 1 s, 60 s) (N4).

Batches (50) and cuts
- `check_run` with 0, 1, 49, 50, 51, 99, 100, 101, 120 path findings and 7 path-less ones mixed in: batches `[]`, `[1]`, `[49]`, `[50]`, `[50,1]`, `[50,49]`, `[50,50]`, `[50,50,1]`, `[50,50,20]`, report order kept, the last body completes. Held.
- Message of 70,000 `é`, of 20,000 four-byte emoji: 63,999 bytes, marker last; 64,000 bytes exactly: not cut; 64,001: 64,000 with marker; an `é` straddling the cut: 64,000. Title of 300 emoji: 255 characters (992 bytes). Line 0: `start_line` 1. 10,000 path-less findings: summary of 65,535 characters with the marker. Held (char boundaries by construction: `char_indices`).
- Partial failure: POST 201, PATCH 1 200, PATCH 2 502 twice, then the completion body: CBK-0545, `sent_updates` 1, completed. Held.

SARIF and fingerprints
- 9,000 findings whose indented file is 13.3 MB: written compact, 9.6 MB, nothing dropped, no line (deviation 1). One 11 MB finding: a valid 344-byte file, 0 results, `codebaseDropped` 1. 25,000 tiny: nothing dropped. 25,000 notes then 1 error: the error kept, the last note dropped. Same bytes twice. 25,010 path-less: a kept result keeps the print it has undropped. Held.
- Line and severity changes keep the print; two identical findings get two, and fixing the first gives the second the first's print (documented behaviour). `project`/`path` `None` and `Some("")` collide (documented: "empty when none"). A NUL inside a field collides: rule `a`, code `b\0c` and rule `a\0b`, code `c` give the same print (N3).
- `--sarif-category /x` and `""`: exit 2, but the message is clap's `error: invalid value for one of the arguments`, without CBK-0541 (N2).

Exit code: in every binary run above the exit code with `--annotate github` equals the one without it (0 or 1, `--strict` included).

## The new checks on the code before the change (own worktree and target for each test commit)

| Test commit | Result there |
| --- | --- |
| 3f72418 (J1, stub `to_sarif_with`) | 10 of 24 fail; **pass** on the stub: `nothing_is_dropped_within_the_limits`, `the_rules_of_a_cut_run_are_those_of_its_results`, `the_same_findings_give_the_same_bytes` (and the 11 old `formats` tests) |
| 29056ff (J2) | 8 of 8 fail |
| fa47371 (J3) | 18 of 18 fail |
| e1432a8 (J4, binary of before) | 8 of 9 fail; **`usage_errors_exit_2` passes** on the old binary (clap refuses the unknown flags with 2) |
| b3fc359 (J5 codes) | 1 of 1 fails |

Every test commit compiles on its own. The tests that pass before the change are N1 and N2.

## Changed tests and fixtures

- `formats__sarif.snap` (3f72418): only `automationDetails` and five `partialFingerprints` added; no line removed. Setup change, nothing weakened.
- `crates/codebase-report/tests/checks.rs` (changed in d8c1ef1): `&[x.clone()]` → `std::slice::from_ref(&x)`, the same two assertions. Nothing weakened.
- `crates/codebase/tests/check_annotate.rs` (changed in fda1e29), `past_25000_findings_...`: the exact line "keeps 25000 of 25001 ... at most 25000 results" and `codebaseDropped == 1` became "kept ≤ 25,000, dropped ≥ 1, the line names 10000000 bytes, `codebaseDropped` = dropped, errors kept first". **Weakened**, named in the report. Accepted: the J4 line only asks for "the drop line on stderr and the unchanged exit code", which the new version still asserts, and the exact 25,000 is asserted in `sarif_limits`; the old assertion was wrong about which limit fires.

Touches: every file changed is in `touches`; no decision or contract text edited (the mission file got its status and Log only); no new third-party crate (`sha2`, `ureq`, `serde_json` are workspace pins; `Cargo.lock` adds only `codebase-github` and two edges); `examples/` untouched; no real secret (the canary only).

## The public API (step 4)

- `Client::loopback_for_tests` is `pub` in every build of `codebase-github`; only the binary may depend on the crate (`deny.toml` ban + selftest case) and it calls it under `#[cfg(debug_assertions)]` only. No bypass today; gating it (`cfg(debug_assertions)` or a feature) would make it structural (N5).
- `Sleeper` is an open trait and `Bodies` are caller strings: neither reaches the token or the URL. `Token` has no accessor; `authorization` and `scrub` are private. No other path.

## The five deviations

1. **SARIF written compact before dropping** (file over 10,000,000 bytes indented). Accepted. The contract's byte limit is on the file; a smaller encoding of the same document keeps more results, stays deterministic, and a file within the limit keeps today's bytes (checked: `nothing_is_dropped_within_the_limits` compares with `to_sarif`). It is documented in `docs/ci.md` and the module doc. Missing: a test of the compact-without-drop branch (N7); my attack covers it.
2. **J4 25,001 test rewritten after its commit.** Accepted (above).
3. **`checks.rs` changed after its commit** (`from_ref`). Accepted, cosmetic.
4. **`check::Ci` and `run_ci`** instead of new `Options` fields, because `pending.rs` and `update.rs` are outside `touches`. Accepted: `run` delegates to `run_ci` with the default, `print_findings` keeps its behaviour for the other callers.
5. **A pull-request event without a head sha falls back (CBK-0542)** instead of using `GITHUB_SHA`. Accepted: the merge commit of `pull_request` (or the default branch of `pull_request_target`) would not show the annotations on the pull request (F10), so posting there would succeed and show nothing.

Not a deviation but a choice the contract left open: F4 "standard output only" makes `--annotate github` with `--format json|sarif|github` a usage error. This is the contract's own branch for that answer. The research row rests on a page that names stdout and is silent on stderr; that is an inference from silence, and the strict branch is the safe one.

## Non-blocking findings

- N1 `crates/codebase-report/tests/sarif_limits.rs:368` `the_rules_of_a_cut_run_are_those_of_its_results` passes on the stub: with 25,000 warnings and 1 error, dropping one warning leaves the rules `e`, `w` whether or not the rules follow the kept results. A cut that drops every result of one rule would test it.
- N2 `crates/codebase/tests/check_annotate.rs:555` `usage_errors_exit_2` passes on the binary before the change and asserts no code. In fact an invalid `--sarif-category` never shows CBK-0541: clap is built without `error-context`, so the `value_parser` message is replaced by `error: invalid value for one of the arguments` (the same as `--today` today). The CBK-0541 message, its fix and its docs link exist only for `--sarif-category` without `--format sarif`. Assert the code in stderr, and check the category in `ci_of` instead of a clap `value_parser`.
- N3 `crates/codebase-report/src/sarif.rs:110-131` the NUL separator is ambiguous when a field contains NUL (shown above). Rule ids, codes and paths cannot hold NUL in practice; a delegated tool's message could. Length-prefixing each field would remove it; it changes every print, so decide before anyone stores `codebaseFinding/v1`.
- N4 `crates/codebase-github/src/lib.rs:344-345` a server that accepts and never answers holds the step 123 s per request (60 s global timeout, retry); a POST, three PATCHes and the completion can take minutes. A shorter global timeout, or a total budget for the posting, would bound it.
- N5 `crates/codebase-github/src/lib.rs:321` `loopback_for_tests` (plain HTTP, token included) is compiled into release builds of the library.
- N6 J5's `git grep -n "api.github.com" -- crates tests` also finds the earlier `codebase-store/src/releases.rs:23`, `crates/codebase/src/main.rs:533`, `tests/frozen_ci.rs:30`, `tests/support/toolcli.rs`: the line cannot be literally true; the mission's own hits are the two expected ones. The check should name new hits only.
- N7 No test reaches the compact-without-drop branch of `to_sarif_with` (`sarif.rs:323-331`).
- N8 A `PATCH` retried after a `5xx` or a timeout may append the same annotations twice (the API appends); a `201` without an id leaves an `in_progress` check run behind with `created: false`. Accept or document.
- N9 A 403 carrying an unparsable `retry-after` is taken as a rate limit, so it reports CBK-0544 rather than CBK-0543. Cosmetic.
- N10 The drop line names the byte limit only when both limits applied (25,001 large findings).

## Notebook candidates

- A refusal message must not quote the secret it refuses: a URL rejected for carrying credentials was echoed whole (B1). Redact userinfo and query from any URL put in a message, and scrub the token from every message, not only from response text.
- clap is built without `error-context`: a `value_parser` closure's message (with its CBK code) never reaches the user. Validate options that need a DEC-0039 message after parsing.
- A usage-error test that only checks exit 2 passes before the feature exists (clap exits 2 on unknown flags): assert the code too.
- A test of a cut that keeps every rule cannot see a rules-of-dropped-results bug: build the drop so that one rule disappears.
- NUL-joined hashes are ambiguous when a field may contain NUL; length-prefix fields in a fingerprint meant to last.
- Disk: the scratch volume of this session filled twice during the review (other sessions' targets: 19 G, 14 G, 12 G); a full-suite rebuild needs about 12 G. Set `CARGO_INCREMENTAL=0` and delete one's own target dir after a review.
