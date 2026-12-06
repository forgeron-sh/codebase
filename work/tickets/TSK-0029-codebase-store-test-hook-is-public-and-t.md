+++
id = "TSK-0029"
title = "codebase-store: test hook is public and two tests are guards"
status = "triage"
priority = ""
source = "NB-0029 (archive/notebook/NB-0029-codebase-store-test-hook-is-public-and-t.md)"
closed_by = ""
+++

From the review of MIS-0021. `Options::test_hook` is a public `#[doc(hidden)]` field that nothing in production sets but nothing prevents. `online_a_corrupted_kept_download_is_replaced_by_a_new_download` and `a_download_broken_midway_leaves_nothing_and_the_next_install_succeeds` pass before their feature (guards). `cargo deny` warns `unused-wrapper` for `codebase` on `codebase-fetch` until the binary uses it (MIS-0022).
