+++
id = "TSK-0044"
title = "Leftovers after the hardening of INI-0003"
status = "triage"
priority = ""
source = "NB-0044 (archive/notebook/NB-0044-leftovers-after-the-hardening-of-ini-0003.md)"
closed_by = ""
+++

From the review of MIS-0028. A CEL `expr` rule with 100 nested `(` aborts `codebase check` in a DEBUG build with a stack overflow (exit 134; 50 levels are fine); the release build returns CBK-0303 from the cel parser own limit; the cause is in the cel dependency or `expr.rs`, not touched. The sweep of leftover holder temporaries makes a take cost in proportion to the size of `locks/slots` (100 000 unrelated files: about 110 to 130 microseconds becomes about 26 to 30 ms; the directory does not shrink afterwards); not documented in `docs/resources.md`. On Windows `same_file` cannot see a link swapped in for the open and swapped out before the re-check (no `file_index` in std). A file planted at the first temporary name of a process makes the holder write fail with no retry at the next counter. A selector diagnostic echoes the whole selector (1 000 000-pair `!(` gives 4 MB on stderr). `codebase lock` drops comments in `[files.*]`, normalises quoting and adds `layers = []` when missing; the docs say "the layout Codebase writes" without mentioning comments. The selector tokenizer builds the whole token vector before checking the depth (about 65 MB RSS for 1 000 000 `(`). Still open from before: NB-0037 (the layer merge drops entries starting with `!`), NB-0036, NB-0039, NB-0040.
