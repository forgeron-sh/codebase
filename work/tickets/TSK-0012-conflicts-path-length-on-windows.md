+++
id = "TSK-0012"
title = "conflicts/<path>/base adds about 35 characters to a path"
status = "triage"
priority = ""
source = "NB-0012 (archive/notebook/NB-0012-conflicts-path-length-on-windows.md)"
closed_by = ""
+++

From the review of MIS-0016. On Windows the handoff files could reach MAX_PATH for a long repository path. Not run on macOS or Windows.
