+++
id = "NB-0024"
title = "Two round-4 tests of codebase-fetch do not distinguish old code from fixed code"
status = "open"
+++

From the reviews of MIS-0020. `links_through_links_are_still_followed_once_each` and `the_most_nodes_with_the_most_names_stay_within_the_bound` pass on the code before round 4: they are regression guards. Their comments say so; a test that fails before the fix is still wanted.
