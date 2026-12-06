+++
id = "TSK-0021"
title = "MIS-0020 review leftovers"
status = "triage"
priority = ""
source = "NB-0021 (archive/notebook/NB-0021-mis-0020-leftovers.md)"
closed_by = ""
+++

From the reviews of MIS-0020. Not blocking, to settle when the crate is merged: the CBK-0491 text says to raise `max_record_bytes` but the effective limit is `min(max_record_bytes, max(16 x max_path_bytes, 64 KiB))`; zip entries made on a system other than Unix or DOS (for example macOS, made-by 19) carrying symlink attributes are extracted as regular files; `g` pax records are not counted in `max_entries`; no total deadline on a download (a drip of one byte per idle timeout holds a thread until the 1 GiB cap); a tar cut at an entry boundary inside an intact gzip is accepted; Windows reserved names, trailing dots and spaces and 8.3 names are accepted on every system and the Windows symlink code is only compiled by CI; an artifact whose URL ends in `.checksums` collides with the scratch directory of `create_entry`; `HTTPS://` in a redirect is refused; no test against a TLS server or a real proxy; the memory tests are Linux only; `records.rs` relies on the `tar` 0.4.46 rule that only an `x` record sets `size`, so a version bump needs the check again; `docs/fetch.md` carries review history; the stream cap has no test of its own.
