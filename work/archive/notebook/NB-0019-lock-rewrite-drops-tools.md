+++
id = "NB-0019"
title = "codebase lock erases the tools when the lock cannot be parsed"
status = "fixed"
+++

From the review of MIS-0019. `crates/codebase/src/extends.rs` reads the existing lock with `Lock::parse(..).ok()` and falls back to no tools, so a rewrite of a broken lock silently drops every `[[tool]]` entry. Refuse, or warn, instead. Fix in the first mission that touches `extends.rs`; it is a loss of the trust anchor.

Fixed by MIS-0024 (2026-11-28).
