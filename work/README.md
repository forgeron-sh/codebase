# How work is done in this repository

This is the internal process of the agent that builds Codebase. It replaces the Jig and Bench tooling the first design relied on: there is no CLI, no `refs/jig/`, no external service. Everything is Markdown with TOML front matter, versioned with the code, edited by hand. The ideas are kept (decision, initiative, mission, acceptance checks), the machinery is not.

```text
work/
  vision.md             what Codebase is for
  decisions/            DEC-nnnn-<slug>.md   choices and their reasons
  initiatives/          INI-nnnn-<slug>.md   tiers of the roadmap (design/12)
  missions/             MIS-nnnn-<slug>.md   one bounded piece of work, with its acceptance checks
```

## Decisions

A decision records a choice, why, and when to revisit it. Front matter: `id`, `title`, `kind` (`product`, `architecture`, `process`, `tech`), `status`, `supersedes`, `affects`.

| Status | Meaning |
| --- | --- |
| `accepted` | settled. It is the authority: when another document disagrees, the decision wins |
| `proposed` | a recommendation of the design study, not settled. Do not build on it; it waits for the initiative that needs it, and is then accepted, changed or rejected |
| `withdrawn` | no longer relevant; the file says why |
| `superseded` | replaced by the decision named in `supersedes` of another file |

Rules:

- Never change an accepted decision to fit the code. Write a new decision that supersedes it, or stop and ask the owner.
- A mission may accept a `proposed` decision that its own scope needs, when the design study's recommendation is unchanged and the mission's spike (if any) passes. It records that in the decision's file and in the mission's log.
- `design/14-decisions-log.md` is the readable table of all decisions; keep it in step with the files.

## Initiatives

An initiative is a tier of the roadmap (`design/12`), with entry criteria and exit criteria. A mission belongs to one initiative.

## Missions

A mission is one bounded piece of work: a few days, one coherent change, checks that say when it is done. File `missions/MIS-nnnn-<slug>.md`, TOML front matter, then fixed sections.

Front matter: `id`, `title`, `initiative`, `status`, `depends_on`, `decided` (decisions it builds on), `touches` (paths it may change), `risk` (`T0` read-only or docs, `T1` ordinary code, `T2` security, release or schema-breaking), `needs_owner` (inputs only the owner can give).

| Status | Meaning |
| --- | --- |
| `draft` | the contract is incomplete |
| `ready` | the contract and the acceptance checks are complete and every `depends_on` is done: it can start |
| `running` | in progress, on a branch |
| `done` | all milestones pass on the main line |
| `blocked` | stopped on a `stop_when` condition or a missing input; the Log says what is needed |

Sections: **Objective**, **Why**, **Constraints**, **Out of scope**, **Context** (design files to read), **Spikes** (technology checks to run first), **Milestones and acceptance checks**, **Stop when**, **Log**.

How a mission runs:

1. Read the mission, the decisions it cites and the design files in Context. Nothing else is needed.
2. Run the spikes first. A spike is a small, timeboxed experiment with a pass/fail criterion written in the mission. Record the result in the Log and settle the decision it concerns. A failed spike stops the mission (`blocked`), it is not worked around.
3. Write each milestone's acceptance checks **first**, as failing tests or commands under the paths the mission lists, and commit them on their own. They are not frozen: a test that is wrong may be fixed, and the report says which and why. Never weaken, delete or skip one only to get green.
4. Implement until the checks pass. One commit per milestone, Conventional Commits.
5. Never edit a decision, a check or the mission contract while the mission runs. If something is missing, set `status = "blocked"`, write what is needed in the Log, and ask.
6. When all milestones pass, set `status = "done"`, add the Log entry, open or update the pull request.

## Who runs a mission

A mission runs in its own thread: one coder session carries it out, one fresh reviewer session checks it once, blocking findings get one targeted fix round, and the full gate runs once, in CI (DEC-0065, which supersedes DEC-0052; there are no lanes). A contract is linted before it is set `ready` (`prompts/contract.md`). The flow is in `FLOW.md`, the role prompts in `prompts/`, the coder's and reviewer's files of a mission in `runs/MIS-nnnn/`, the traps reviews found in `notebook/`, and the cost of each mission in `flow-log.md`. Steps 1 to 6 above are the coder's; the reviewer never edits code or tests.

## Technology checks (TC-nn)

`design/11` §12 lists the technology choices (a template engine, an expression language, a git library...) that are hypotheses until tested. Each has an id `TC-nn`. The mission that first needs one runs its spike. Starting hypotheses: `adopt` (use it, no spike), `trial` (spike at the start of the first mission that uses it), `assess` (spike before deciding, the choice may fail), `hold` (avoid).

A technology that passes its spike is recorded in its decision (`kind = "tech"`) and pinned to an exact version in `Cargo.toml`.

## Standing rules

- No GPL, AGPL or LGPL dependency. Exact versions pinned, no `^`, no `*`.
- No real secret in the repository, fixtures or logs.
- Everything in this repository is in English, except the French summary at the top of `design/00-index.md`.
- Conventional Commits, no attribution lines in commit messages.
- Jig and Bench (the owner's earlier method tooling, Jig being renamed "mini factory") are not dependencies. They may be adopted later; nothing here should assume them.
