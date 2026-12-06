+++
id = "TSK-0005"
title = "A moved managed file conflicts when its text changes upstream"
status = "triage"
priority = ""
source = "NB-0005 (archive/notebook/NB-0005-moved-managed-file-has-no-merge-base.md)"
closed_by = ""
+++

From the review of MIS-0013. A `before` migration that moves a managed file leaves no merge base at the new path: the file conflicts as 'added on both sides' when it differs from the layer's render, even if the user never edited it. `design/04` section 5.2 applied literally gives this. Moving the base entry along with the file would change the design; add a J2 check for an unedited moved file whose text changes upstream once decided.
