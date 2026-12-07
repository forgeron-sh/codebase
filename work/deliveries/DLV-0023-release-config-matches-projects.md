+++
id = "DLV-0023"
title = "Release, stage 1: the release configuration lists exactly the publishable projects"
status = "planned"
goal = "`codebase check` fails a repository whose release configuration misses a publishable project or names something that is not one."
origin = "human"
initiative = ""
plan = "DEC-0088"
appetite = "1 week"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

Stage 1 of DEC-0088 §4. Stages 2 and 3 are planned only when this one is done.

## Exit criteria

- [ ] Kinds can be marked publishable, and a repository declares its versioning (`linked` or `independent`).
- [ ] The rule `release-config-matches-projects` reads `release-please-config.json` and `.release-please-manifest.json` and reports each publishable project missing from them and each entry that is not a publishable project, with its fix in the finding.
- [ ] Run on a copy of stackforge (release-type node, 6 packages, linked versions, per RES-0004): the result is recorded in the mission's report, and any finding there becomes a stackforge issue, not a fix in this delivery.

## Risks

Where publishable kinds live depends on DLV-0019 (extensions declare kinds): if DLV-0019 is not done, the mission marks kinds in today's layers and the migration carries the mark.

## Out of scope

`codebase release plan` against release-please (stage 2), `release prepare` and `release tag` (stage 3), publishing (a task of a `publish` workflow), forge settings (DLV-0009).
