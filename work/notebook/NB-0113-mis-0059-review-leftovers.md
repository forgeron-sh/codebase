# NB-0113: MIS-0059 review leftovers

status = "open"

Non-blocking findings of the MIS-0059 review (`work/runs/MIS-0059/review.md`).

- N1: the allowlist checker of `publish` (`xtask/tests/release_workflow.rs`, `commands()` and `foreign_code`) can still be bypassed. `echo $'a\'b' ; id ; echo $'c\'d'` inverts its quote state (the `$'...'` ANSI-C escape), and `printf -v` builds `$(` or sets `PATH`, `PS4` at run time (`echo "${x@P}"`, `test -v "a[$x]"`, `[ "$x" -eq 1 ]`, `set -x`, `ls`). The review-2 bypasses of MIS-0045 are refused, which is what MIS-0059 J1 asks. A next step: read `$'...'` with its escapes (or refuse `$'`), refuse `printf -v`, `@P`, `test -v`, the numeric operators of `[` and any `set` other than `-euo pipefail`, or shrink the list (`printf`, `test`). A person who can edit `release.yml` can also edit the checker: it guards against review slips.
- N2: `docs/ci.md` is not in the `touches` of MIS-0059; its one line about the pinned checkout was left out (reverted before the merge). Base 1.4.0's CHANGELOG, `docs/release.md` and `docs/update.md` say it.
- N3: `gh release create` is accepted with any arguments (`--repo other/repo`, `--target`, `--notes-file`); the checker holds only the subcommand.
- N4: `codebase update` prints no line when it brings in the install step on a `git:` or `path:` policy (NB-0110 N4): needs `crates/codebase/src/update.rs`, outside the contract of MIS-0059.
