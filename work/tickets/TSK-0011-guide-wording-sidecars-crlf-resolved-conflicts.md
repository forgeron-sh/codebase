+++
id = "TSK-0011"
title = "Guide wording: sidecars, CRLF, resolved conflicts, unrelated changelogs"
status = "triage"
priority = ""
source = "NB-0011 (archive/notebook/NB-0011-guide-wording-sidecars-crlf-resolved-conflicts.md)"
closed_by = ""
+++

From the review of MIS-0016. (1) The rule 'edit only the files listed' conflicts with the rule that asks to delete `.rej` and `.upstream` sidecars, which are not in the list: say that sidecars are the exception. (2) The guide never shows a CR and does not say a file is CRLF. (3) After a failed `--continue` the guide still lists resolved conflicts with their old line ranges. (4) A region conflict of one layer shows the changelog of another layer first.
