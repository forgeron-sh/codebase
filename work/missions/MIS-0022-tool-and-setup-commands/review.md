# MIS-0022 review, round 1 (light lane, head beeca58)

Written by the orchestrator from the reviewer's message (the session cannot write files).

Verdict: valid, no blocking finding. J1 to J3 hold; tests replayed on the commits before the code (9 of 9, 4 of 4 and 4 of 6 failed there). fmt, clippy, nextest (854 passed, 9 skipped), the new tests 3 times, deny, `xtask shop --check` and a release build without warnings.

Attacks held: hostile `releases/latest` answers (tags with traversal, backslash, newline, NUL, escape sequences, duplicate keys, a tag that does not match the template, string `"false"`, a 300 MB body capped at 1 MiB, 403/429/404/500, a redirect to http) never produced a version or touched a file; the debug-only loopback variable is absent from the release binary and ignored by it; no token or `Authorization` header sent; the 24 h cache is keyed by API base and repository, tolerates a future date or garbage; contract editing keeps comments and order for dotted keys, a missing table, quoted keys and a `[toolchain.tools.acme]` table, and refuses inline tables, `from`, duplicate keys and names with a dot with nothing written; `setup --frozen` writes nothing and contacts only the lock's URLs.

Findings (fixed in 42a268a and 7d36f09 unless noted): N1 `setup` wrote a `tofu` entry the policy forbids (a repository left non-conform), N2 a hostile `tag_name` reached the terminal raw, N3 `1.2.0.` and `1..2` accepted by `is_exact_version`, N7 an HTTP status error exited 1 instead of 4, N5 wording. Not fixed, notebook: N4 a J3 test that cannot fail on missing commands, N6 a CRLF contract becomes LF, N8 plain `fs::write` of the lock and the contract (crash window between the two writes, detected by `check`).

Not run: macOS and Windows.
