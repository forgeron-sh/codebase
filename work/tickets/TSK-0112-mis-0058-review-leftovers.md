+++
id = "TSK-0112"
title = "MIS-0058 review leftovers"
status = "triage"
priority = ""
source = "NB-0112 (archive/notebook/NB-0112-mis-0058-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the two MIS-0058 reviews (`work/runs/MIS-0058/review.md`, `review-2.md`).

- N1 (**fixed, MIS-0063 J2**, test `a_permission_change_after_the_proof_fails` in `xtask/tests/corpus_workflow.rs`): the `corpus.yml` line checker accepted a `chmod`, `chown` or `setfacl` that reopens the file commands or `$RUNNER_TEMP` after the proof step (`xtask/tests/corpus_workflow.rs:660`). Refuse permission changes in `replay` other than the committed ones, or move the proof into the replay step, right before `sudo -u corpus`.
- N2 (fixed by MIS-0061: the overlay runs `format` before the tests): `mdx .#format` is blind (unstable exit status) under the `corpus` user: dispatch 47515522880 says `soak: week not counted`, where the run as the runner's user (47509663604) counted. Find why before the cache goes on by default (DEC-0066).
- N3: `verify`: a task that recreates a link from git (`git checkout`) writes through the committed absolute target into the working tree; `docs/cache.md` should say so.
- N4: `verify`: the rewritten link makes `git diff --exit-code` tasks look not reproducible (CBK-0611), and `--fix` removes a good record.
- N5: `verify` in a linked worktree: git in a task writes the user's `.git/worktrees/<n>/index` through the absolute `gitdir:`; `docs/cache.md:167` says `.git` is only read (older than this mission).
- N6 (**fixed, MIS-0063 J2**, test `check_report_reads_a_report_and_refuses_one_the_schema_does_not_allow` in `xtask/tests/corpus.rs`): `corpus --check-report` trusted the report's `soak` instead of computing it again from the commits (`xtask/src/corpus/mod.rs:160`).
- N7: `tasks_differ` (a task in one run only, `mod.rs:1165`) is not a soak reason.
- N8 (**fixed, MIS-0063 J2**, test `an_env_variable_named_like_a_keyword_is_accepted_but_a_key_is_not` in `xtask/tests/corpus_workflow.rs`): the `corpus_workflow` case rule refused env names `PATH`, `NAME`, `ID`, `RUN`; restrict it to keys outside `env:`.
- N9: the harness and the corpus share the user `corpus` during the replay, so the corpus can still rewrite its report before the seal (`docs/corpus.md`, Limits). A second user for the harness would close it.
