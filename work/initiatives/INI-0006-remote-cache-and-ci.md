+++
id = "INI-0006"
title = "Remote cache and CI"
justified_by = ["DEC-0026", "DEC-0027", "DEC-0025"]
status = "active"
+++

## Outcome

REAPI client tested against bazel-remote; trusted-ref write policy; sharding once `--affected` exists (DEC-0055). Since DEC-0053 the CI reporting half (annotations, SARIF, flaky, observe) is INI-0010.

## Entry criteria

INI-0004: the cache is on by default.

## Effort

8 to 12 weeks (estimate). Detail and kill criteria in `design/12-roadmap.md`.

## Missions

- MIS-0068: the REAPI client, tested against bazel-remote.
- MIS-0069 (to write when MIS-0068 is done): wire it into `codebase run` behind `[remote]` configuration, writes only from a trusted ref.

## Log

