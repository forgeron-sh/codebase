+++
id = "TSK-0038"
title = "codebase run: limits of the output and the signals, written in words"
status = "triage"
priority = ""
source = "NB-0038 (archive/notebook/NB-0038-codebase-run-limits-of-the-output-and-th.md)"
closed_by = ""
+++

From the reviews of MIS-0026. A task that ended on its own whose output is held by a process that left its group (`setsid`) and writes at least every 2 s keeps the run waiting until its timeout or a Ctrl-C and is then reported `timed out` although it exited 0; docs/run.md should say so. After one or two signals consumed during the scheduler phase, a blocked flush needs one more signal (a supervisor single SIGTERM stops the tasks, then Codebase waits for the SIGKILL). The drain rule is worded for a stop before the exit: for a stop after the exit the bound is 2 s after the last read before the stop. A signal arriving after the last wait and before `finish` may leave the summary unwritten (a window of microseconds). When one stream is blocked nothing more is written to either, including Codebase own stderr lines. Output not written is lost on abandon.
