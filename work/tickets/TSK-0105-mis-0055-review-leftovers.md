+++
id = "TSK-0105"
title = "MIS-0055 review leftovers"
status = "triage"
priority = ""
source = "NB-0105 (archive/notebook/NB-0105-mis-0055-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings from the five review rounds of MIS-0055 (local cache).

- N12: `deny.toml:177` and `cargo doc` in `confined.rs:215` (inherited, see NB-0104).
- N19: collisions of output names on macOS and Windows are untested (CI runs Linux only).
- N21: the cache is untested on a case-insensitive file system.
- N22: residual: a wildcard in a later component of `outputs` deletes every untracked or ignored file it matches; documented in `docs/cache.md`; outputs should name one build directory.
- N24 to N27: closed in fix round 4.
- N28: the glob check of a project directory skips unreadable patterns (uncacheable elsewhere); add a one-line comment saying so.
- N29: a project directory starting with `!`, `^` or `@` is refused though the walk would be safe; a deliberate over-refusal consistent with the matcher.
- Not re-run in round 5: the 2,200-case generated attack, forged records and crash repros of round 4 (they held in round 4 and the code they cover did not change).
