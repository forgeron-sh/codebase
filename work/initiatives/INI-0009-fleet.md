+++
id = "INI-0009"
title = "Fleet: status across the organisation and the update bot"
justified_by = ["DEC-0014", "DEC-0029", "DEC-0036", "DEC-0044", "DEC-0045"]
status = "planned"
+++

## Outcome

`codebase status` for one repository and `codebase status --org <org>` for an organisation, from reports that each repository's CI publishes (DEC-0029, still `proposed`: CI artifacts first, then a fleet branch of the policy repository). `codebase fleet update` updates the repositories of the fleet by pull request: the fleet is the GitHub custom property `codebase` (`enrolled` or `paused`), the bot updates the enrolled repositories whose lock is behind the target, and the operator can only narrow a run (DEC-0045). A conflicted update becomes a draft pull request with the guide of INI-0002 attached, so that an agent can be asked to finish it (DEC-0044, bot mode). One change of the `base` layer is rolled to every repository of the group by `fleet update` pull requests, at least 80 % of them without a manual conflict (the revisit trigger of DEC-0014).

This scope was part of INI-0002 until 2026-11-23, when the owner split it out: INI-0002 is the update of one repository, this initiative is the fleet.

## Entry criteria

INI-0002 done. The `base` layer v1 is used by the group's repositories (dogfooding D3 of `design/12-roadmap.md` §5). DEC-0029 accepted or replaced. GitHub only (DEC-0036).

## Exit criteria

1. The status report of a repository (`codebase-status/1`, `design/09` §2) is written by `codebase status --json` and published by CI on the default branch.
2. `codebase status --org <org>` lists the repositories with their layer versions, conformance, waivers and the age of their last report, from CI artifacts (`design/09` §3 option A and §4).
3. `codebase fleet update --to <layer>@<version>` selects the enrolled repositories that are behind, with `--repos`, `--exclude`, `--layer` and `--dry-run` narrowing only, and opens or updates one pull request per repository and layer, idempotently (`design/09` §5 and §5.1).
4. A conflicted update is pushed as a draft pull request with the conflicts checklist and the guide of `codebase update --handoff`.
5. One `base` layer change is rolled to all the group's repositories, at least 80 % without a manual conflict.

## Effort

3 to 5 weeks (estimate). Detail and kill criteria in `design/12-roadmap.md`.

## Missions

`MIS-0062-status-json` (2026-12-05, in review): `codebase status [--json] [--latest]`, the report `codebase-status/1` of one repository (exit criterion 1); its id collides with the Action mission MIS-0062 and is to be renumbered by the thread. `status --org`, `fleet update` and the publishing of reports (DEC-0029) are later missions. Open questions that weigh on this initiative: `design/15-open-questions.md` Q3 (the Forgeron customer repositories as the first external fleet), Q13 (the group's fleet dashboard as a Forgeron tool) and Q14 (where the policy repository lives); DEC-0029 is `proposed`.
