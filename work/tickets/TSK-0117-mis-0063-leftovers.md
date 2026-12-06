+++
id = "TSK-0117"
title = "MIS-0063 leftovers"
status = "triage"
priority = ""
source = "NB-0117 (archive/notebook/NB-0117-mis-0063-leftovers.md)"
closed_by = ""
+++

Points left by the coder of MIS-0063 (the contract named this note NB-0116; that number was taken by MIS-0062 on `main` in the meantime).

- N1: NB-0103 N6, N7, N8 and N9 (check-run links, the generated `check.yml` checking the contract twice, a deleted `check` workflow, `checks-report` on a push to `main`) need `crates/` or `layers/` and stay open by the owner's scope (CI files and xtask only).
- N2: NB-0112 N3, N4, N5 (`verify`), N7, N9 and NB-0113 N2, N4 stay open: outside the contract.
- N3: the soak recomputation of `corpus --check-report` reads the report's own `totals` and records; a report whose `totals` and `soak` were forged together still reads. The report job relies on the seal for that (`docs/corpus.md`, Limits).
- N4: the permission rule of `corpus_workflow.rs` is a word scan of the lines from the proof step on: it does not follow a command built at run time (`$cmd`), and only the two committed commands (`install -d -m 0700`, `chmod 0400`) are allowed by exact line. A change of either committed line needs the constant `COMMITTED_AFTER_PROOF` changed with it.
- N5: the release checker holds the committed `gh release create` text in `COMMITTED_CREATE` (`xtask/tests/release_workflow.rs`): changing the release notes or the title in `release.yml` needs that constant changed too.
- N6: the NB-0100 measure is three runs of one day on one runner type; a warm `check` job at 4 min 14 s (run 47529144183) is already close to the 5 minute threshold the note sets. Measure again after the next mission that adds tests.
- N-review-1: the `release.yml` checker still accepts quoted or escaped test operators (`[ "$TAG" "-eq" 1 ]`, `-\eq`) and a quoted `-v` for `printf` (`printf "-v" X y`). Refuse them.
- N-review-2: the checker accepts `${!TAG}`, `$[TAG]` and a non-numeric `${TAG:TAG}` offset. Refuse `${!`, `$[` and non-numeric offsets.
- N-review-3: the contract template's `touches` should list `work/flow-log.md` and `work/initiatives/` (J4 changed them).
