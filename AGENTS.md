# Codebase: instructions for agents

Codebase is the contract of a repository: it forms, certifies, updates and, later, runs the tasks of repositories in any language. Everything in this repository is written in English, except the French summary at the top of `design/00-index.md`.

The way work is organised (decisions, initiatives, missions, spikes) is in `work/README.md`. Read it before starting a mission.

The accepted decisions in `work/decisions/` are the authority; a decision's `status` is in its front matter. When another document disagrees with an accepted decision, the decision wins. A `proposed` decision is a choice not yet settled: do not build on it as if it were.

## Where things are

- `work/` decisions, initiatives and missions, and the process (`work/README.md`). Edited by hand.
- `design/` the design study; `design/12-roadmap.md` is the plan, `design/11` the architecture. `research/` primary-source surveys.
- `crates/`, `xtask/`, `layers/`, `schema/`, `tests/` appear with MIS-0000 and the missions after it. Check which exist before assuming.
- The next mission to run is the first one with `status = "ready"` whose `depends_on` are all `done`.

## Rules

- Never edit a decision, a mission contract or a frozen acceptance check during a mission. If one is wrong, set the mission `blocked` and ask the owner.
- Do not add attribution lines to commit messages. Conventional Commits.
- No real secret in the repository, fixtures or logs. Exact versions pinned, no `^`.
- No GPL, AGPL or LGPL dependency.
- Rust: `unsafe` forbidden, no `unwrap`, `expect`, `panic` or indexing in library code; the exceptions are listed in `design/11` §6.
