+++
id = "NB-0012"
title = "conflicts/<path>/base adds about 35 characters to a path"
status = "open"
+++

From the review of MIS-0016. On Windows the handoff files could reach MAX_PATH for a long repository path. Not run on macOS or Windows.
