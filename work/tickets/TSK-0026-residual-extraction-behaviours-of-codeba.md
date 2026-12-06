+++
id = "TSK-0026"
title = "Residual extraction behaviours of codebase-fetch not decided"
status = "triage"
priority = ""
source = "NB-0026 (archive/notebook/NB-0026-residual-extraction-behaviours-of-codeba.md)"
closed_by = ""
+++

From the reviews of MIS-0020. A repeated tar file entry with the same content and a different non-setuid mode is accepted and the first mode wins. The refusal of non-ASCII link names and targets and of trailing dots or spaces is a deliberate limit that may refuse a tool whose release holds such a link. The macOS NFC/NFD and Windows trailing-dot escapes were never reproduced on those systems: check them in CI or on a real machine.
