# The targeted review

Managed by the `nanofactory` layer.

A targeted review exists because, in the repositories this method comes from, an independent reviewer found defects that the author's own tests did not: a path that escaped its directory, a token printed in a diagnostic, a wrong cache key, files deleted before a cache miss. It also exists in a narrow form because open-ended adversarial reviews, without a stopping rule, cost more session time than the code itself.

## When

Only when the mission's `review` field names at least one trigger (`fs`, `secrets`, `input`, `concurrency`, `contract`, `data`; see `METHOD.md` section 7). The agent that runs the mission may add a trigger it discovers; it may not remove one.

## Who

A fresh session or a sub-agent that did not write the code. It gets the contract (`mission.md`) and the diff. It may read the report afterwards, to compare, but it starts from the code.

The reviewer never edits code or tests. It writes `review.md` in the mission's folder.

## How

1. Read the riskiest invariant the contract names. If there is none, write one from the triggers before starting.
2. Try to break it. Write the attempts as tests or commands, in a temporary directory. **Never touch files outside the repository and the temporary directory**, and never system files.
3. Then read the rest of the diff once against the triggers.
4. Write the verdict.

## What blocks

A finding blocks only with a test that fails on the reviewed commit: an input or a state, and the wrong result it produces. A missing test, a style point, or a better design is not blocking: it goes under "Non-blocking", and the author turns it into a ticket in `work/tickets/triage/` if it is worth keeping.

Do not flag: formatting the check already enforces, naming preferences, alternative designs that are not wrong, and anything outside the diff that the mission did not make worse.

## Rounds

- Verdict `valid`: the mission goes on to close.
- Verdict `not_valid`: the author fixes the blocking findings, once, and the reviewer checks only those fixes and what they touch.
- Still `not_valid` after that round: the mission becomes `problem`, and a human decides (fix again, accept as is with a note, split, or abandon).

## `review.md`

```
+++
mission = "MIS-nnnn"
verdict = "valid"            # valid | not_valid
triggers = ["fs"]
round = 1
+++

## Invariant attacked
One sentence.

## Attempts
What was tried, and the result of each.

## Blocking
B1. Scenario: input or state → wrong result. Where. The failing test.

## Non-blocking
- One line each.
```
