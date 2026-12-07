+++
id = ""
type = "QST"
title = "Should a lint run that fails with diagnostics be reusable from the cache?"
status = "open"
priority = "low"
source = "MIS-0103"
closed_by = ""
blocking = false
+++

## What

MIS-0103 asked for "a second run with the cache is a hit with the same diagnostics". With `-D warnings` a crate that has a warning exits non-zero, and a failed task is never cached (`docs/cache.md`), so its second run is a miss and clippy runs again. The hit is checked on a clean crate (same, empty diagnostics), and the crate with a warning is checked to report the same diagnostic on both runs. A hit that replays diagnostics needs a task that passes with diagnostics, for example a linter run without `-D warnings`.

Question for the owner: is re-running clippy on a crate that still has a warning acceptable (a lint that fails is usually being fixed), or should a failure be cached when its inputs are unchanged? The second would change the cache rules of `docs/cache.md`.

## Where

`docs/cache.md` (the table of results); `crates/codebase/tests/engine_clippy.rs`.
