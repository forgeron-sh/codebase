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

- MIS-0069: the REAPI client, tested against bazel-remote.
- MIS-0070: wire it into `codebase run` behind `[remote]` configuration, writes only from a trusted ref.

## Log

- 2026-12-05: MIS-0069 done (PR 75): the REAPI client, tested against bazel-remote 2.5.0 in CI; DEC-0026 accepted. Next: MIS-0070, wire it into `codebase run` (config, lookup on a local miss, upload on a trusted ref); fix NB-0121 N1 (stalled stream) first.
- 2026-12-05: MIS-0070 in review (PR pending): `codebase run` reads and writes a remote REAPI cache behind the local one (`[remote]` of the machine's `config.toml`, reads anywhere, writes only from a trusted ref, soft failures), proven against bazel-remote in CI; NB-0121 N1 fixed. DEC-0027 followed for the client, acceptance asked of the owner.
