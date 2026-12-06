+++
id = "TSK-0022"
title = "A streaming xz decoder with an output limit is needed"
status = "triage"
priority = ""
source = "NB-0022 (archive/notebook/NB-0022-streaming-xz-decoder.md)"
closed_by = ""
+++

From the reviews of MIS-0020. tar.xz is refused by `codebase-fetch` (CBK-0490). `lzma-rs` 0.3.0 decodes a whole xz block into memory before writing it, and a hand-written scanner of the LZMA2 chunks diverges from it (MIS-0020 review round 2). A real answer is a decoder with a `Read` interface and a hard output limit (a streaming decoder in Rust, or `liblzma` behind the same limits with a C compiler already required by `ring`). Until then a tool whose release exists only as tar.xz cannot be installed.
