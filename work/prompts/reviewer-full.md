# Reviewer, full lane

Everything in `reviewer-light.md` applies (step 2 included: the CI run on the reviewed sha stands for fmt, clippy and the full suite), and in addition, all of it your own work whatever the CI says:

1. Attack the mission's invariants from a scratch crate OUTSIDE the repository (never inside it), depending on the crates by path, with real files, real processes and real git repositories, not simulations. Report each attempt and its result. For a mission that writes into a user's repository, try at least: a path that escapes the root, an interrupted run, a re-run on its own result, a dirty tree.
2. Run every new check against the code before the change (a scratch worktree outside the repository, with its OWN `CARGO_TARGET_DIR` for each worktree: a shared one runs a stale binary). List which new checks fail there; a new check that passes on the old code proves nothing.
3. Read every changed existing test and fixture with its lines and say whether an assertion was weakened or only the setup changed. Check that each checks commit compiles on its own.
4. Read the whole public API the mission touches for any open trait, caller-supplied closure or other path that can bypass a rule the mission says it enforces.
5. Run the differential and the concurrency tests the mission names 5 times in a row and record the times.
6. After a fix round, you are a fresh reviewer: re-verify the blocking findings of the previous review from your own code, write `review-2.md` (then `review-3.md`), and confirm the fix did not touch what was out of scope.
7. After 3 rounds, say so in the review: the mission is set `blocked` and the owner decides.
