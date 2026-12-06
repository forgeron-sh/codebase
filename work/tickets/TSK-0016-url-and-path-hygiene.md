+++
id = "TSK-0016"
title = "The manifest accepts control characters and an empty host"
status = "triage"
priority = ""
source = "NB-0016 (archive/notebook/NB-0016-url-and-path-hygiene.md)"
closed_by = ""
+++

From the review of MIS-0018. `bin_path` accepts a NUL; a URL may hold a newline or space, an empty host (`https:///x`) or userinfo (`https://@evil/x`). The contract's rules are met, but MIS-0020 (fetch) must not rely on the manifest check for a well-formed URL: refuse control characters and an empty host there or here. The JSON Schema is also looser than the parser (`bins = []`, `platforms = []`, duplicate platforms, ranged `tag`); `minItems = 1` closes two of them.
