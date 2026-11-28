+++
id = "NB-0025"
title = "Disk use of codebase-fetch beyond max_extracted_bytes is not bounded"
status = "open"
+++

From the reviews of MIS-0020. Directory entries and the block rounding of up to 100 000 small files (about 400 MB with 4 KiB blocks, not measured) are not counted in `max_extracted_bytes`. Documented without a figure in `docs/fetch.md`. Measure it, then count blocks.
