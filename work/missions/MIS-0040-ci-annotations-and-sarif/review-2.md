# MIS-0040: review, round 2 (full lane)

Reviewer: fresh session, `work/prompts/reviewer-full.md`, round 2 of at most 3. Reviewed: the fix round `bd239dd` (tests) and `a87456a` (fix) on `claude/optimistic-ptolemy-frzxhv`, at `2a242e2`. Linux only; CI not triggered (the launch forbids it), macOS and Windows not run. Scratch target directories, the attack crate (`attack40r2`, path dependency on `codebase-github`) and the binary driver were outside the repository and deleted at the end.

## Verdict: valid (approve)

B1 is fixed: no URL in `GITHUB_API_URL`, refused or accepted, got the token printed, through the library or the real debug binary (attempts below). The fix weakens no check, N2 is fixed correctly, and the full workspace suite is green. Two new non-blocking findings (R2-N1, R2-N2). The merge rule still needs the CI run on the three systems (J5 last item), which this review cannot give.

## Commands (Linux, sha 2a242e2, own `CARGO_TARGET_DIR`, `CARGO_INCREMENTAL=0`)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo nextest run --workspace --locked` | 1384 run: 1384 passed, 10 skipped, exit 0 (120 s); round 1 had 1382, the two new tests make 1384 |
| CI | not run (launch) |

## B1, re-verified

The fix (`crates/codebase-github/src/lib.rs:147-155`): the refusal no longer quotes the URL at all, only the reason; `Client::make` (`lib.rs:337-341`) also scrubs the token from the refusal. The parse itself is unchanged: the same URLs are accepted and refused as in round 1.

Library, from `attack40r2` (three tokens: the canary, a mixed-case one, a `ghs_`-shaped fake), each check looking for the token whole, case-insensitively, percent-encoded, and its 12-character prefix:
- 26 refused URLs per token, through `Client::new` and `Client::loopback_for_tests` (156 refusals): userinfo (`user:tok@`, `tok@`, `:tok@`), `host@tok`, query (`?access_token=tok`, `?tok`), fragment (`#tok`, `/#/tok`), `http://` with the token in the userinfo and in the path, `HTTPS://`, `ftp://`, the bare token, leading and trailing space, a newline, the token as a port, `%2F`, `..` before and after, the token in a host with `_`, in `[...]`, followed by `!` or `%40`, an ANSI escape, the empty string. Every one refused with CBK-0546; the token in none of `Debug`, `Display` or `message`. Held.
- Accepted URLs with the token in the path (`/api/<tok>`, `/<tok>/v3/`) and in the host (`<tok>.example`, `<tok>`), each posted to: a closed loopback port (`io: Connection refused`), a server answering 500 that echoes the request line in the reason phrase, a header and the body, a 301 whose `Location` carries the path and the token (1 request, not followed), a 404 echoing the path, and the real HTTPS route through the environment proxy (`CONNECT proxy failed: 502`). Every `Posting` reason holds `***` where the token was, never the token. Held.
- `HTTPS_PROXY`/`ALL_PROXY` with the token in the proxy's userinfo, as the proxy host, and in its path: the reasons are `Connection refused` / `failed to lookup address`, no token. Held.

Binary (the debug `codebase` of this sha, built in the scratch target, driven by a Python script, `CODEBASE_TEST_LOOPBACK`, `GITHUB_TOKEN=<canary>`, a `pull_request` event): 17 values of `GITHUB_API_URL` (the refused forms above, the token as host, as path with a 201/200 server, with an echoing 500, a 301 to a URL with the token, an echoing 404, and a closed port) × violating and conforming fixture × with and without `--strict` = 68 runs. The canary is in no stdout, no stderr, no file under the repository, the event directory and `CODEBASE_HOME`; every refused URL gives CBK-0546 and no connection; every exit code equals the one of `codebase check` without `--annotate` (1 / 0). 0 failures.

Other places a URL or the token could be echoed: `ureq` transport errors go through `quote` (scrub, escape, scrub, cut: `lib.rs:436-458`); `describe` names only `/repos/{repository}/...` (repository checked by `valid_repository`), never the base; the success line names the id, the commit and the repository; the binary never prints the `Debug` of `Client` (`grep` of `crates/codebase/src`). Redirects are not followed (`max_redirects(0)`, checked above).

## The checks of the fix round on the code before the fix

Worktree at `bd239dd` (tests only, on top of `d6a331d`) with its own target: it compiles on its own, and all three new or changed checks fail there: `client::a_refused_base_url_does_not_show_the_secret_it_carries`, `check_annotate::a_token_in_the_api_url_is_never_printed`, `check_annotate::usage_errors_exit_2` (`["--format", "sarif", "--sarif-category", "/lead"]: error: invalid value for one of the arguments`). The 26 other tests of the two files pass there, as they should.

## Changed tests: nothing weakened

- `usage_errors_exit_2` (changed after its commit, named in the fix report): each case now asserts its code on stderr as well as exit 2 and an empty stdout; stronger. `--annotate gitlab` moved out of the loop with exit 2 asserted and no code (clap's own refusal of an unknown value: right, it has no CBK code).
- The two new tests add assertions only. No other test or fixture changed.

## N2: `ci_of` (`crates/codebase/src/main.rs:556-592`)

Run against the debug binary:

| Arguments | Exit | Standard error |
| --- | --- | --- |
| `--format sarif --sarif-category /x`, `x/`, `=` (empty), 300 characters, a backslash | 2, stdout empty | `error[CBK-0541] ... is not a SARIF category: write 1 to 100 ...` |
| `--sarif-category bad/` (no `--format sarif`), `--format text --sarif-category ok` | 2 | `error[CBK-0541]: --sarif-category goes with --format sarif only` + fix + docs |
| `--format sarif --sarif-category ok/cat` on a violating fixture | 1, SARIF on stdout | none |
| `--format sarif --sarif-category /x --annotate github` | 2 | CBK-0547 (the first rule that fails) |
| `--annotate gitlab`, `--sarif-category` without a value, `... --contract` | 2 | clap's generic line (unchanged from before) |

`ci_of` is called on the one path that uses the category (`main.rs:648`) before anything is evaluated or printed; `--contract` still conflicts through clap. Right. Only the shape of the message is off (R2-N1).

## Scope

The fix round changed `crates/codebase-github/src/lib.rs`, `crates/codebase-github/tests/client.rs`, `crates/codebase/src/main.rs`, `crates/codebase/tests/check_annotate.rs`, `docs/ci.md` and `work/runs/MIS-0040/fix-round-1.md`: all within `touches`. No decision, no mission contract, no `examples/`, no dependency, no `Cargo.lock` change; no secret (the canary only).

## Milestones after the fix

J3 holds now (`a_refused_base_url_does_not_show_the_secret_it_carries` covers the canary in the URL). J4 holds, and its usage line has a check that can fail (`usage_errors_exit_2` asserts the code). S4, J1, J2, J5 unchanged from round 1 (J5 on Linux, CI not run).

## Non-blocking findings

- **R2-N1** `crates/codebase/src/main.rs:585` prints `error{message}` where `message` is `[CBK-0541] `/x` is not a SARIF category: ...` (`crates/codebase-report/src/sarif.rs:357-361`): the line reads `error[CBK-0541] ...` without the `:` after the code that every other line of `codebase` has, and with the fix and the docs inline instead of the `= fix:` / `= docs:` lines of its sibling CBK-0541 and CBK-0547 messages. DEC-0039's parts are all there, so it is a shape inconsistency, not a missing part.
- **R2-N2** `crates/codebase-github/src/lib.rs:269-276` the `Debug` of `Client` prints the checked base URL; when a user puts the token in the host or the path of `GITHUB_API_URL` (both accepted), `format!("{client:?}")` shows it. The binary never prints it; a later caller of the library could. Redacting `base` or printing only its authority would close it.
- Round 1's N1 and N3 to N10 are still open (left so by the fix round); N2 is closed.

## Notebook candidates

- `Token::scrub` replaces every occurrence of the token's text: with a very short token (one letter) every message is mangled (`c***nnot be the b***se URL`). Harmless for real tokens; a minimum length in `Token::new` would make it impossible.
- A fix that removes a value parser in favour of a check after parsing must reproduce the message shape of its neighbours: the code in the CBK message came back, the `:` did not.
