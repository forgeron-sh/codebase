+++
id = "TSK-0122"
title = "MIS-0070 leftovers: restored counted before the local lookup, wording, endpoint not named"
status = "triage"
priority = ""
source = "NB-0122 (archive/notebook/NB-0122-mis-0070-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0070/review.md` (verdict valid).

- **N1.** The end line counts `restored` when the record was written to the local store, before the local `find` accepts it: with a wrong-key, `../` or symlink record the task ran and the line still said "1 restored". Count it after the lookup.
- **N2.** The soft-failure warning reads `codebase: warning: <what>: <error>` rather than the text of C4; it never names the endpoint.
- **N3.** The start line says "reading and writing" even if the server later turns out to refuse updates (said once then, as a warning).
- **N4.** `Level::fill` checks local blobs in an odd order (digest validity after `blob_file`); harmless.
- **N5.** A server that serves wrong bytes under the right digest is covered only by the in-memory fake, not against bazel-remote.
- **N6.** NB-0121 N2 to N8 are still open (N1 is fixed by this mission).
