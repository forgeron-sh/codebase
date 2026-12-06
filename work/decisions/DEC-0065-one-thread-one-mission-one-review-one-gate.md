+++
id = "DEC-0065"
title = "One thread per mission, one fresh review, one targeted fix round, the full gate once in CI; no lanes"
kind = "process"
status = "superseded"
superseded_by = "DEC-0081"
supersedes = ["DEC-0052"]
affects = ["work/FLOW.md", "work/README.md", "work/prompts/"]
+++

## Context

DEC-0052 ran a mission with a coder and a fresh reviewer in a `light` or a `full` lane; the `full` lane (every `T2` mission) took up to three reviewer rounds, attacks from outside the repository and the new checks replayed on the old code, and the full gate (fmt, clippy, the workspace tests) ran up to three times: by the coder, by the reviewer and by the orchestrator, beside CI. On MIS-0054 to MIS-0058 that cost more session time than the code (`work/flow-log.md`: four and five review rounds, rounds 2 and 3 of MIS-0057 on a line checker). The owner decided on 2026-12-05, in chat: no more lanes, move fast, run the gate only once, and one thread per mission.

## Choice

1. **One thread, one mission.** Each mission runs in its own thread of the project, started by the coordinator: one coder session carries it from the contract to the pull request; one fresh reviewer session checks it. The coordinator only starts threads and reads their result.
2. **No lanes.** `risk` stays in the front matter (it says what a mission touches), but it no longer changes the flow. A `lane` key is ignored.
3. **One review, one fix round.** One fresh reviewer pass, never the coder. Blocking findings go back to the same coder session once, as one targeted fix round; the reviewer of the fix checks only the blocking findings and the diff of the fix (the same reviewer session when it is still open, else a fresh one with that narrow scope). A second fix round only if that check finds the fix itself wrong; after it, the mission is `blocked` and the owner decides. A blocking finding is still only one that makes a milestone line false or breaks a rule of `AGENTS.md`; the rest goes to the notebook.
4. **The full gate runs once, in CI.** The `ci` workflow's `check` job (fmt, clippy, the workspace tests, `codebase check`) on the pull request's head is the gate. Nobody runs the full suite locally: the coder runs `cargo check`, clippy and the tests of the crates it touches; the reviewer runs the mission's new tests by name; the orchestrator runs nothing and merges on the verdict and the green `check` (or a reduced run whose `scope` cites a green full run).
5. **Old-code replay only for checks that guard a fix**, built once per mission in one scratch worktree with its own target directory (or `sccache` when present), and only those tests are run there. A new feature's checks are not replayed.
6. **Contracts are linted before `ready`** (`work/prompts/contract.md`): every path a milestone needs is in `touches` (the root `codebase.lock` whenever `layers/` changes, the schema files of every report the mission extends), every command a check names exists, every check can be run before merge or is marked as a post-merge step, the mission fits one coder session (else it is cut).

## Consequences

- `work/FLOW.md`, `work/README.md` and `work/prompts/` say this; `reviewer-light.md` and `reviewer-full.md` become one `reviewer.md`.
- Missions written before this decision keep their text; where they say `full` lane, this decision wins.
- The measure stays: `work/flow-log.md` keeps one row per mission, the lane column becomes the number of fix rounds. If a defect a reviewer would have caught in a second round reaches `main`, the notebook records it and this decision is revisited.
