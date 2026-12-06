+++
id = "TSK-0041"
title = "codebase run: the review flow of a T2 mission"
status = "triage"
priority = ""
source = "NB-0041 (archive/notebook/NB-0041-codebase-run-the-review-flow-of-a-t2-mis.md)"
closed_by = ""
+++

From MIS-0026. Three full review rounds were needed and each found a new class of defect in the code the previous fix had added: round 1 memory, round 2 ordering and shutdown of the output design that fixed it, round 3 only notebook items. Each fix round touched the architecture of the output; the second round fixed what the first fix broke. A review that targets the NEW design of a fix (as round 2 and 3 did) is what found the regressions; a re-review of only the original findings would have missed them. Also: the J3 tests were written after most of the J3 code (the J2 code commit already held it), shown failing only against the stub; the coder report.md files are written by the orchestrator because subagents cannot write files. CI portability: tests used only by Unix or Linux items need their imports, constants and structs gated (four CI rounds were spent on unused imports under -D warnings on macOS and Windows).
