+++
id = "INI-0002"
title = "Update and agent handoff: three-way update, migrations, check-update, and conflicts an agent can finish"
justified_by = ["DEC-0014", "DEC-0044"]
status = "planned"
+++

## Outcome

`codebase update` brings a repository made by `codebase new` and `codebase add` to a newer version of its layers: it renders the old version and the new one from the layers, merges them three-way into the working tree file by file according to each file's ownership (`managed`, `regions`, `seeded`, `patch`), runs the layers' migrations, and ends with `codebase check`. `codebase check-update` says whether an update is available without changing anything. When an update leaves conflicts, the user can resolve them by hand, abort to the exact tree they had, or hand the update to an AI agent: `codebase update --handoff` writes a guide that an agent follows, and `codebase update --continue` verifies the result (no marker left, no edit outside the conflicted files, `check` green). Codebase never calls a model (DEC-0044).

The fleet (status across an organisation, the update bot, the choice of repositories) is not part of this initiative: it is INI-0009, which starts when this one is done.

## Entry criteria

INI-0001 done (done 2026-11-23).

## Exit criteria

1. `codebase update` merges three-way per ownership mode, falls back to two-way with `CBK-0412` when the old render cannot be reproduced (`design/04` §5.4), and is tested on Linux, macOS and Windows.
2. Migrations are data: every operation of `design/04` §8 has before and after fixtures, is idempotent, runs in its phase, and a `command` step is refused.
3. `codebase check-update` reports with the exit codes 0, 10, 11 and 2 and a versioned JSON, and changes no file.
4. A conflicting update stops with markers and a state file; `--abort` restores a byte-identical tree; `--continue` refuses leftover markers and edits outside the allowed files, and finishes only when `check` passes.
5. `--handoff` writes a guide that is a pure function of the state file, byte-identical on the three systems (golden tests), and a scripted agent that reads only the guide finishes the conflicting update of the shop example with `check` green.
6. The shop example (`examples/shop`) is updated from a layer v1.0.0 to v2.0.0 in three scenarios: clean, conflicting, and resolved by the scripted agent.
7. The spike TC-04 (three-way text merge) is recorded in a `tech` decision.

## Effort

4 to 6 weeks (estimate). Detail and kill criteria in `design/12-roadmap.md`.

## Missions

| Mission | Objective | Depends on |
| --- | --- | --- |
| MIS-0009 | the three inputs of an update: old render verified against the recorded hashes, new render, working tree; the plan per file; latest tag | MIS-0006 |
| MIS-0010 | three-way text merge with git-compatible markers and unified diffs, spike TC-04 | MIS-0009 |
| MIS-0011 | the merge per ownership mode (`managed`, `regions`, `seeded`, `patch`) and the two-way fallback, as a pure function | MIS-0009, MIS-0010 |
| MIS-0012 | the `codebase update` command: clean tree, questions, dry run, conflict styles, `extends`, lock and answers, `check` | MIS-0011 |
| MIS-0013 | migrations as data and their runner, before and after phases | MIS-0012 |
| MIS-0014 | `codebase check-update`: exit codes and JSON, no change | MIS-0009 |
| MIS-0015 | a pending update: state file, `--continue`, `--abort`, `--status` | MIS-0012 |
| MIS-0016 | the agent handoff: `GUIDE.md`, the three versions of each conflict, `--handoff` | MIS-0015 |
| MIS-0017 | end to end on the shop: clean, conflicting and agent-resolved updates from v1.0.0 to v2.0.0 | MIS-0013, MIS-0014, MIS-0016 |

MIS-0010 and MIS-0014 can run in parallel once MIS-0009 is done. Only MIS-0010 has a spike (TC-04). The owner's open point is DEC-0050 (the old version of a `path:` layer); no mission waits for it, because the missions use the two-way fallback of `design/04` §5.4 for `path:` layers and test the three-way merge with `git:` layers.
