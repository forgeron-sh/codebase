# MIS-0090 report (coder)

Stopped before any code: the mission is `blocked` on a contract defect (see its Log).

J1 turns every `[hooks]` entry that is not `codebase:check` or `codebase:commit-msg` into a contract error. Two valid fixtures, `tests/fixtures/contract/valid/forgeron.toml` and `tests/fixtures/contract/valid/all-sections.toml`, hold the old command-line form (`codebase commit-msg`, `codebase check --staged`, `codebase run check ...`) and are read by the parse, JSON Schema and several CLI tests. Both are outside `touches`, so they cannot be updated in this mission.

Needed from the owner: put `tests/fixtures/contract/valid/` in `touches` (the fixtures are then rewritten to the built-in step form), or keep old-form entries valid until MIS-0094. The contract should also say whether `pre-push` entries are validated now (this mission neither installs nor runs `pre-push`, but the fixtures use it).

S1 was not run. No milestone was built.
