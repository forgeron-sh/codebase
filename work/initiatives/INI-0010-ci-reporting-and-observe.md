+++
id = "INI-0010"
title = "CI reporting and observe"
justified_by = ["DEC-0053", "DEC-0036", "DEC-0025"]
status = "done"
+++

## Outcome

Annotations through the Checks API with a fallback to workflow commands, SARIF within GitHub's limits, task-level flaky reporting with test outcomes read from JUnit XML, and an observe mode (a write-diff on every system) that runs on a schedule on Codebase's own repository. None of it touches the cache key, the record or the restore path.

## Entry criteria

INI-0003 done (DEC-0053).

## Effort

3 to 5 weeks (estimate); the study of 2026-12-03 puts the three missions at 6 to 8 agent-days.

## Missions

MIS-0040 (reporting facts, annotations and SARIF limits), MIS-0041 (flaky reporting and JUnit), MIS-0042 (observe, write-diff). The initiative is done with the three missions. The Linux ptrace tracer (R13 of the study: reads, undeclared inputs, `--fix-inputs`) is not part of it and is not planned in any initiative yet: it waits for its spike (S5, TC-22) and a mission written then (`docs/observe.md` states the limit, DEC-0025 is partly `proposed`).
