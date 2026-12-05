+++
id = "DEC-0052"
title = "A mission is run by a coder and a fresh reviewer, in a light or a full lane"
kind = "process"
status = "superseded"
supersedes = []
affects = []
+++

## Context

Missions MIS-0000 to MIS-0012 were each carried out by one agent that wrote the checks, the code and the log, and the result was read by the owner. That works while the owner watches every mission, and it has no independent control: the agent that wrote the code is the only one that says it is right.

The `forgeron-sh/minifactory` repository ran the same kind of work with a lighter method (its DEC-0002 and `work/FLOW.md`): one coder session, one fresh reviewer session that never edits code, two lanes chosen by the kind of work, prompts kept as files, a log that measures the cost of each mission and a notebook of the traps reviews found. It ran ten missions, a lock defect and a `--timeout` overflow were found by its reviews, and a coder resumed with the findings fixed in about 8 minutes where a new fixer took 13.

## Choice

1. Two roles: the `coder` carries out the mission (tests first, then code, then a report; tests are not frozen); the `reviewer` is a fresh session that checks the result and never edits code or tests. The reviewer is never the coder.
2. Two lanes, from the mission's `risk`: `T0` and `T1` run `light` (one reviewer pass; the coder is resumed once with the blocking findings), `T2` runs `full` (a fresh reviewer per round, up to 3 rounds, with attacks from outside the repository and the new checks replayed on the old code). A mission may set `lane` in its front matter to override this.
3. A blocking finding is only one that makes a line of the mission's checks false or breaks a rule of `AGENTS.md`. Everything else goes to the notebook, `work/notebook/`.
4. After 3 rounds a mission the reviewer still refuses is set `blocked`, and the owner decides.
5. The prompts are `work/prompts/`, the flow is `work/FLOW.md`, the measure is `work/flow-log.md`. A launch names a prompt, a mission and a commit.

Everything else of `work/README.md` stands: decisions are the authority, and a mission contract and a decision are never edited during a mission. What changes: acceptance checks are no longer frozen (they were in MIS-0000 to MIS-0012); a coder may fix a wrong test and says so in the report, and the reviewer judges whether an assertion was weakened.

## Consequences

- The reports and reviews of a mission live in `work/runs/MIS-nnnn/`, so existing mission files stay as they are.
- A lighter lane stays only if it finds as many blocking findings as the full one would have, on work of the same kind (`work/flow-log.md`).
- Not taken from minifactory: its mission folders (one file per mission stays), its `drives` and `model` fields, its CLI and `refs/` store. Only the way of working is reused.
