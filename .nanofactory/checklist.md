# Checklists

Managed by the `nanofactory` layer.

## A. Before a mission is `ready` (contract lint)

Most blocked missions in the repositories this method comes from were blocked by a defect of the contract, not of the code. Check each line; fix the contract before starting.

- [ ] The mission belongs to the active delivery of `work/plan.md`, and says how it serves it.
- [ ] The goal is one behaviour, stated so that someone else could tell whether it is met.
- [ ] Out of scope is written: what a reasonable agent might do and must not.
- [ ] Every acceptance check is a command or an observation that exists today in this repository (no command to be invented, no check that only works after the merge).
- [ ] Every decision in `decided` is `accepted`. None is `proposed` or `superseded`.
- [ ] `depends_on` missions are `done`.
- [ ] `touches` lists the files and folders the work is expected to change (indicative).
- [ ] `closes` lists the tickets the mission finishes.
- [ ] The `review` field names the triggers that apply (`.nanofactory/METHOD.md` section 7), or is `[]`.
- [ ] When `review` is not empty, the contract names the riskiest invariant, in one sentence.
- [ ] The mode is `afk`, or `hitl` with the decision a person must take named.
- [ ] "Stop when" says what done looks like, and what makes the agent stop early.
- [ ] `budget` is set, in minutes, and fits the work.
- [ ] The mission has its number, given by the orchestrator or the owner.
- [ ] The mission fits in one pull request.

## B. Before a mission is `done`

- [ ] Every acceptance check of the contract passes, and the report says how each was checked.
- [ ] Tests came before the code where there is behaviour; a test changed after its commit is named in the report.
- [ ] The repository's check passes locally.
- [ ] No secret, no real personal data, in code, fixtures or logs.
- [ ] Every deviation from `touches` or from the contract is named in the report.
- [ ] Documentation that the change makes false is updated in the same pull request.
- [ ] Non-blocking findings are tickets in `work/tickets/triage/`, without a number; the tickets of `closes` are `done`.
- [ ] The targeted review, if any, is `valid`, or a human accepted the remaining findings.
- [ ] `report.md` has its full front matter (`.nanofactory/templates/report.md`); the mission's status is `done`; both are in the same pull request as the code.
- [ ] The mission wrote no shared file: not `plan.md`, not a delivery, not `product.md` or `architecture.md`.
- [ ] `python3 .nanofactory/check.py` passes.
- [ ] The pull request says what was verified and what was not.
