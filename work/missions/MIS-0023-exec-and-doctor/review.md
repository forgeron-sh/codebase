# MIS-0023 review, round 1 (light lane, head f77176c)

Written by the orchestrator from the reviewer's message (the session cannot write files).

Verdict: not valid, one blocking finding, fixed in round 1 of the coder (16415f7). J1 to J3 held as written; tests replayed on the commits before the code (9 of 10, 4 of 5 and 10 of 10 failed). fmt, clippy, nextest (899 passed, 9 skipped), the new tests 3 times, deny and shop clean on Linux.

B1 (blocking, reproduced on the built binary): `doctor` printed URL userinfo of `GOSUMDB` and `GOFLAGS` when the password held `/`, `#`, `?`, `,` or a space (`without_userinfo` ended the authority at the first such character before searching `@`); `proxy_host` printed the user name for `http://alice:pa/ss@proxy.example`. Fixed: any word holding `@` or `://` is redacted as a whole, GOFLAGS shows flag names only, the proxy host is read after the last `@`.

Attacks that held: exit codes 0, 1, 42, 255 passed through, a signal is CBK-0511; empty command name, `..`, a directory name: CBK-0509; a store path with `:` refused; a symlinked binary refused by `locate`; the cwd is not searched through empty PATH entries; under `env -i` the child sees exactly the allowlist plus PATH and GOTOOLCHAIN; `--print-identity` runs nothing; the identity is the same whatever CODEBASE_HOME, HOME or TMPDIR, with no CR and no absolute path; a 100 MB `go.mod` is read.

Notebook items: the `doctor` home check can say `ok` when the user cannot create the home (mode bits, not ownership); `docs/exec.md` overstated the cwd rule (fixed); `GOFLAGS` values (fixed); `go.mod` pin parsing (tab separator, comment, invalid UTF-8: fixed); identity hashed CRLF bytes (fixed by normalising); native files read without a size bound and through symlinks; `probe()` cleanup removes an existing file of the same name on AlreadyExists; non-UTF-8 PATH directories not found by the lookup; Windows PATH quoting; the full cargo path printed by `doctor`.

Not run: macOS and Windows (strict allowlist without SystemRoot, PATHEXT, env name case), a full disk, a CPU without SSE4.2, non-root permission checks beyond one uid run.
