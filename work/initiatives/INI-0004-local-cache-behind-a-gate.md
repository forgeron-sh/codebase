+++
id = "INI-0004"
title = "Local cache behind a gate"
justified_by = ["DEC-0022", "DEC-0023", "DEC-0024"]
status = "planned"
+++

## Outcome

A machine-wide store shared by worktrees, keys per specification, `--summarize` and `explain hash`. The cache becomes default only after the differential corpus has run clean for eight consecutive weeks.

## Entry criteria

INI-0003 done; a corpus of at least 15 repositories assembled.

## Effort

8 to 12 weeks plus 8 weeks of soak (estimate). Detail and kill criteria in `design/12-roadmap.md`.

## Missions

MIS-0039 (`--affected`, DEC-0055) may start before the corpus exists: it does not touch the key, the record or the restore. The contracts of the cache missions follow DEC-0054 (one key, `ActionResult` records).
