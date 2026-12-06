+++
id = "TSK-0009"
title = "The state and conflicts/ have no size cap"
status = "triage"
priority = ""
source = "NB-0009 (archive/notebook/NB-0009-state-has-no-size-cap.md)"
closed_by = ""
+++

From the review of MIS-0016. `update --handoff` stores three versions of every conflicted file in `state.json` and under `.codebase/update/conflicts/`: a 6 MB conflicted file gave an 18 MB state, and non-UTF-8 files are stored as hex, about twice the size. Store a digest and re-read `yours` from `git`, or cap the size.
