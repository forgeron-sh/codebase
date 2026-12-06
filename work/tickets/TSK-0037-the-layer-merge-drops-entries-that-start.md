+++
id = "TSK-0037"
title = "The layer merge drops entries that start with `!`"
status = "triage"
priority = ""
source = "NB-0037 (archive/notebook/NB-0037-the-layer-merge-drops-entries-that-start.md)"
closed_by = ""
+++

From MIS-0025. `codebase_contract::merge` (`merge_arrays`) drops every entry starting with `!` from both sides when a layer and the repository state the same list, so an input exclusion such as `"!src/gen/**"` or a `"!replace"` marker can vanish in a repository that uses `extends`. The plan reads `!replace` from the source text to compensate; exclusions are lost. No fixture reproduces it through a layer (a layer would have to state the same project override). Decide the merge rule for `!` entries in arrays and test it through a layer.
