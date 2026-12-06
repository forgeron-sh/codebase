+++
id = "TSK-0082"
title = "leftovers of the MIS-0044 review"
status = "triage"
priority = ""
source = "NB-0082 (archive/notebook/NB-0082-mis-0044-review-leftovers.md)"
closed_by = ""
+++

- `layers/base/layer.toml`, question `logo`: the regex allows `..` segments and any path, and only the default path is seeded. A non-default answer makes the README point outside the repository or to a missing file. Forbid `..`, and either check the file exists or seed the mark at the answered path.
- `layers/base/layer.toml`, question `description`: `^[^<>\r\n]{1,160}$` lets NUL and U+2028 into README.md. Use a class without control and separator characters.
- `security_contact` has no validation (older than MIS-0044): `<script>` lands in SECURITY.md as written. Add a `validate` like the other questions.
- A layer mission's `touches` must list the root `codebase.lock` and the determinism test of `crates/codebase/tests/layers_new.rs` (also NB-0081).
- The symlink escape of `--into-existing` (`crates/codebase/src/scaffold.rs:251`) is MIS-0046.
