# NB-0109: MIS-0057 review leftovers

status = "open"

Non-blocking findings of the three MIS-0057 reviews (`work/runs/MIS-0057/review.md`, `review-2.md`, `review-3.md`).

- N1: a path measured non-reproducible at the first commit is excluded for the whole replay, so a week can count as clean while blind on a main output (in the replay before the `CARGO_INCREMENTAL=0` fix, `dist/fd` was excluded for every later commit, one changing `src/walk.rs` included, and the run exited 0). Make an excluded main output a finding, or do not count that week in the soak.
- N2: the snapshot matcher (`xtask/src/corpus/snapshot.rs`) ignores `!` patterns, other spellings of `.git` and nested repositories. It only reports too much (a false false hit on a `!` pattern); align it with Codebase's own matcher.
- N3: the secret scrub of the harness is a denylist and misses `SSH_AUTH_SOCK`, `*_APIKEY`, `DATABASE_URL` and proxy credentials. Matters for local runs only (the job has no secret).
- N4: NB-0108 N1 says the first-commit check cannot see incremental drift; it can, flakily, and then hides that output (see N1).
- N5: third-party code runs in the same job that uploads the report, so it could rewrite the report. A separate upload job reading a checksum, or a report written outside the checkout, would close it.
- N6: the coder did not set the mission `blocked` on the first full run's false hits as Stop-when asks; the cause was an overlay fault, confirmed by review 1 (not a cache bug). Recorded in the mission Log.
- N7: a test parsing `corpus.yml` with a pinned YAML dev-dependency would end the class of line-check bypasses of J3; the contract says "no YAML dependency", so it is the owner's call.
- N8: a block scalar as the value of `uses:` or `permissions:` passes the J3 checks (`xtask/tests/corpus_workflow.rs:295` skips the checks at `:312` and `:317`): `uses: >-` then `actions/checkout@v4` on the next line, or `permissions: >-` then `write-all`. Introduced by fix round 1 (the first checker refused it). Deliberate obfuscation, a one-line fix.
- N9: capitalised keys (`Uses:`, `Permissions:`) pass every version of the checker; whether GitHub reads keys case-insensitively was not checked.
- N10: legitimate edits the checker refuses: "GitHub" or "secrets" in comments and step names, a quoted pinned `uses:`, a backslash in a double-quoted `run:`.
