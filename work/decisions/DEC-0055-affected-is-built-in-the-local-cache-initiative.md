+++
id = "DEC-0055"
title = "`--affected` is built in INI-0004, before the cache gate"
kind = "process"
status = "accepted"
supersedes = []
affects = ["INI-0004", "INI-0006", "INI-0010"]
+++

## Context

`plan --affected` and `run --affected` (`design/06` §9) are needed by sharding and by the Action, and appear in no initiative's outcome (D5 of the preparation study). They are defined by task inputs and keys, and the corpus test C16 of `design/06` covers them.

## Choice

Accepted by the owner's delegation on 2026-12-03 ("tranche D5").

1. INI-0004 builds `--affected`, as its first mission. It uses `git` subprocesses (DEC-0046), errors on a shallow clone that lacks the base, and returns a superset of what changed, never a subset.
2. The mission does not touch the cache key, the record or the restore path, so it may start before the corpus of 15 repositories exists. The corpus remains a precondition of the cache gate, not of this mission.

## Consequences

- INI-0004 gets its first mission (MIS-0039). Sharding (INI-0006) depends on it.
