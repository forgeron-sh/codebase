+++
id = "TSK-0125"
title = "MIS-0091 leftovers: fixtures that the new rules match, bytes read three times, the size has no override"
status = "triage"
priority = ""
source = "NB-0125 (archive/notebook/NB-0125-mis-0091-leftovers.md)"
closed_by = ""
+++

From the coder's report (`work/runs/MIS-0091/report.md`); the mission has not been reviewed.

- **N1 (blocks the mission).** The three rules have `for = "*"` and the repository's own fixtures match them: ten `tests/fixtures/merge/*/markers`, `tests/expect/update/conflict-markers.md` and the fail fixtures of the three rules. `codebase.toml` needs an override of the three ids with `paths` that leave out `tests/fixtures/**`, `tests/expect/**` and `layers/**`, as it does for `no-env-files`.
- **N2.** `max_size` and `forbids_content` read each file through `FileSource::read`: a repository is read once for each of the three rules, with no cache of bytes. A `size` on `FileSource` (and one pass over the files for all content rules) would cost less; it needs `codebase-model`.
- **N3.** `paths` takes `!` globs (the convention of `inputs` and `outputs`), and a glob without a `/` stands for the name at any depth, as `forbids` does. Both are written in `docs/rules.md` and in the schema, but the contract text only said "narrows".
- **N4.** A `fail` fixture that must hold a file over 500 KiB is 512001 bytes in the tree (about 1.5 MB with the two files of `pass`). Compressible in git, still noticeable.
- **N5.** A CRLF conflict block cannot be a fixture: `.gitattributes` (`eol=lf`) rewrites it. The CRLF case is a test of `codebase-rules` (`content_rules.rs`).
- **N6.** `docs/rules.md` is new and lists only these two primitives; the others are in `design/03` section 3.2 only.
