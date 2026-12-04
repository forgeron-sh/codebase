+++
id = "DEC-0053"
title = "INI-0006 is split: the CI half becomes INI-0010 and starts now"
kind = "process"
status = "accepted"
supersedes = []
affects = ["INI-0006", "INI-0010", "INI-0005"]
+++

## Context

INI-0006 bundles two kinds of work: the remote cache (REAPI client, trusted-ref writes, interop and soak), which waits for INI-0004's cache to be on by default, and the CI work (annotations and SARIF, flaky reporting, observe mode, sharding), which depends on neither the cache key nor the restore path. The preparation study of 2026-12-03 (D13) found that the CI half can run during INI-0004's soak without resetting it.

## Choice

Accepted by the owner's delegation on 2026-12-03 ("tranche D13").

1. INI-0006 keeps the remote cache only: the REAPI client, the write policy, the interop job, the remote soak. Its entry criterion is unchanged (INI-0004: the cache is on by default).
2. A new initiative, INI-0010 "CI reporting and observe", takes the CI half: Checks API annotations and SARIF within GitHub's limits, task-level flaky reporting with JUnit outcomes, and observe mode in scheduled CI. Its entry criterion is INI-0003 done, which is true.
3. Sharding stays with INI-0006 until `--affected` exists (DEC-0055); the Action stays where `design/12` puts it (INI-0005), and INI-0010's reporting is what it will call.
4. INI-0010 never changes the cache key, the local record or the restore path: a mission that must, stops and waits for INI-0004's gate.

## Consequences

- `work/initiatives/INI-0010-ci-reporting-and-observe.md` is created; `INI-0006` loses the CI items from its Outcome.
- The remote cache's kill criteria (S1, S3, the remote soak) cannot kill the CI half.
