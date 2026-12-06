+++
id = "TSK-0007"
title = "check-update fails the whole command when one layer cannot be compared"
status = "triage"
priority = ""
source = "NB-0007 (archive/notebook/NB-0007-check-update-one-bad-layer-fails-all.md)"
closed_by = ""
+++

From the review of MIS-0014. A layer locked on a commit, or at a tag whose repository now has no release tag, makes the command exit 1 with `CBK-0407` and no report for the other layers; a CI cannot tell it from a crash. A fleet use (INI-0009) will want a per-layer error in the JSON.
