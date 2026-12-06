+++
id = "TSK-0023"
title = "Time bound of the deep-paths memory test depends on the file system"
status = "triage"
priority = ""
source = "NB-0023 (archive/notebook/NB-0023-time-bound-of-the-deep-paths-memory-test.md)"
closed_by = ""
+++

From the reviews of MIS-0020. `memory::deep_paths_stay_within_the_bound_of_the_path_table` has a 60 s bound; alone in debug it took 14 to 28 s per archive and the whole test 25 to 60 s over repeated runs. It may be flaky on slow CI runners. Reduce the depth or run it only in release.
