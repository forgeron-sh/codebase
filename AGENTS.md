# Hallmark: instructions for agents

Hallmark is the contract of a repository: it forms, certifies, updates and, later, runs the tasks of repositories in any language. Everything in this repository is written in English, except the French summary at the top of `design/00-index.md`.

This repository follows Jig (`/Users/elydelva/Developer/Profesional/jig`) and uses Bench (`/Users/elydelva/Developer/Profesional/bench`) for technology choices.

The decisions in `.jig/decisions/` are the authority. A decision's status is not in its file: run `git log --format=%s refs/jig/log` to see which are accepted. When another document disagrees with an accepted decision, the decision wins. A proposed decision is a choice awaiting a human: do not build on it as if it were settled.

## Where things are

- `.jig/` decisions, initiatives and missions, versioned with the code. Edited by hand until the Jig CLI exists.
- `checks.toml` the checks of the missions, in Assay's format, written by a mission's author, never by its implementer.
- State lives in git refs under `refs/jig/`. Do not move those refs by hand.
- `research/` primary-source surveys. `design/` the design study that precedes the first mission.
- A technology choice is a Bench need and, once evaluated, a Jig decision of kind `tech` citing Bench's verdict.
- `crates/` does not exist yet.

## Rules

- Never edit a decision, a check or a mission contract during a mission.
- Do not add attribution lines to commit messages. Conventional Commits.
- No real secret in the repository, fixtures or logs. Exact versions pinned, no `^`.
