+++
id = "TSK-0040"
title = "codebase run: process control not done"
status = "triage"
priority = ""
source = "NB-0040 (archive/notebook/NB-0040-codebase-run-process-control-not-done.md)"
closed_by = ""
+++

From MIS-0026. Nothing stops a task if Codebase itself is killed (kill -9, power): `PR_SET_PDEATHSIG` and a Windows job object need unsafe in the code that spawns. Windows has no grace before a kill and leaves children after a normal exit; on Windows which console events ctrl-c termination feature catches was not checked. A process that calls `setsid` escapes its group. Bidi override characters (U+202E) are not escaped in task output. `run` and `sh` differ outside quotes (`echo a\ b` is two words in `run`). An interrupt arriving before the first wait lets the first batch of tasks start. The strict environment has no `SystemRoot` or `WINDIR` on Windows (NB-0033), and `cmd` sets `COMSPEC` and `PATHEXT` in a script task, which the test tolerates.
