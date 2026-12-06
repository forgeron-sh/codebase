+++
id = "TSK-0109"
title = "MIS-0057 review leftovers"
status = "triage"
priority = ""
source = "NB-0109 (archive/notebook/NB-0109-mis-0057-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the three MIS-0057 reviews (`work/runs/MIS-0057/review.md`, `review-2.md`, `review-3.md`).

- N1: (fixed by MIS-0058) a path measured non-reproducible at the first commit is excluded for the whole replay, so a week can count as clean while blind on a main output (in the replay before the `CARGO_INCREMENTAL=0` fix, `dist/fd` was excluded for every later commit, one changing `src/walk.rs` included, and the run exited 0). Make an excluded main output a finding, or do not count that week in the soak.
- N2: the snapshot matcher (`xtask/src/corpus/snapshot.rs`) ignores `!` patterns, other spellings of `.git` and nested repositories. It only reports too much (a false false hit on a `!` pattern); align it with Codebase's own matcher.
- N3: the secret scrub of the harness is a denylist and misses `SSH_AUTH_SOCK`, `*_APIKEY`, `DATABASE_URL` and proxy credentials. Matters for local runs only (the job has no secret).
- N4: (fixed by MIS-0058) NB-0108 N1 says the first-commit check cannot see incremental drift; it can, flakily, and then hides that output (see N1).
- N5: (fixed by MIS-0058) third-party code runs in the same job that uploads the report, so it could rewrite the report. A separate upload job reading a checksum, or a report written outside the checkout, would close it.
- N6: the coder did not set the mission `blocked` on the first full run's false hits as Stop-when asks; the cause was an overlay fault, confirmed by review 1 (not a cache bug). Recorded in the mission Log.
- N7: a test parsing `corpus.yml` with a pinned YAML dev-dependency would end the class of line-check bypasses of J3; the contract says "no YAML dependency", so it is the owner's call.
- N8: (fixed by MIS-0058) a block scalar as the value of `uses:` or `permissions:` passes the J3 checks (`xtask/tests/corpus_workflow.rs:295` skips the checks at `:312` and `:317`): `uses: >-` then `actions/checkout@v4` on the next line, or `permissions: >-` then `write-all`. Introduced by fix round 1 (the first checker refused it). Deliberate obfuscation, a one-line fix.
- N9: (fixed by MIS-0058) capitalised keys (`Uses:`, `Permissions:`) pass every version of the checker; whether GitHub reads keys case-insensitively was not checked.
- N10: legitimate edits the checker refuses: "GitHub" or "secrets" in comments and step names, a quoted pinned `uses:`, a backslash in a double-quoted `run:`.

Update 2026-12-05, MIS-0058:

- N1: a task nothing of which is compared at a commit (every output path excluded, or its exit status excluded and no other output) is `blind` in the report; a week with a blind commit does not count (`soak` of the report, the last line of the text, the output `counts` of the job `report`). Each commit lists the paths it excluded.
- N4, and the correction of NB-0108 N1: NB-0108 N1 says the two runs at `start` cannot see Cargo's incremental drift. They can, by chance, and then the output is excluded for the whole replay (N1 above), which is worse than not seeing it. The harness now also reruns without the cache at the last replayed commit; a difference there is `non-reproducible-late`, reported and not excluded, and the week does not count.
- N5: the corpus runs in the job `replay`, which writes the report outside the checkout and seals it with its SHA-256 as a job output; the job `report` runs nothing of the corpus, checks the seal and the schema (`xtask corpus --check-report`) and keeps the report. The residual (a process of the corpus that rewrites both the report and the seal before the seal step ends) is in `docs/corpus.md`, Limits.
- N8: a block scalar as the value of `uses:` or `permissions:` is refused (`corpus_workflow::a_block_scalar_as_the_value_of_uses_or_permissions_fails`).
- N9: a workflow key spelled with another case than the syntax's (`Uses:`, `PERMISSIONS:`) is refused, whether or not a reader takes it (`a_key_spelled_with_another_case_fails`).

N2, N3, N6, N7 and N10 stay open.
