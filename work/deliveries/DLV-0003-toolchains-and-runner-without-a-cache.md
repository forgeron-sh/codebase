+++
id = "DLV-0003"
title = "Toolchains and runner, without a cache"
justified_by = ["DEC-0006", "DEC-0018", "DEC-0019", "DEC-0021"]
status = "done"
+++

## Outcome

`codebase setup`, `exec` and `run` with own Node, Bun and tools, rustup, uv and GOTOOLCHAIN delegated, a lock per platform; task graph, strict env, resource broker, workflows. Forgeron's `bun run check` and pre-push run through `codebase run check`.

## Entry criteria

INI-0001 done.

## Effort

8 to 12 weeks (estimate). Detail and kill criteria in `design/12-roadmap.md`.

## Missions

The toolchain half is cut in `design/12` §3.3: MIS-0018 (tool manifest), MIS-0019 to MIS-0023 as the table says. Only MIS-0018 has a contract; the next ones are written when the one before is done, so that they follow what was built. The engine half (task graph, strict environment, resource broker, workflows, `codebase run`) is cut after MIS-0023.

2026-11-28: the toolchain half is done (MIS-0018 to MIS-0023). The engine half is cut in `design/12` §3.4 as MIS-0024 to MIS-0027; workflows are deliberately not cut.

2026-11-30: MIS-0029 (the Node.js manifest) is done. What is left of the exit criteria: Bun (waits for access to its GitHub releases from the agents' environment), `exec --strict` and `run` on Windows (NB-0045: Node aborts without `SystemRoot`), workflows (not cut), and Forgeron's switch (a Forgeron mission).

2026-11-30: MIS-0030 is done: `exec --strict` and `codebase run` start Node, npm and npx on Windows. Left: Bun (its releases are reachable; MIS-0031 gives it `git-tags`), workflows, Forgeron's switch (not started on the owner's call).

2026-11-30: MIS-0031 is done: `latest` and `tool outdated` for every version source. Next: the Bun manifest (with the tag template of NB-0048/NB-0049), then workflows.

2026-11-30: MIS-0032 is done: Node and Bun are owned through real manifests (`registry/tools/`), installed and run on the three systems by CI. Left of the exit criteria: workflows, and Forgeron's switch (not started on the owner's call).

2026-11-30: MIS-0033 is done: workflows in the `design/02` form, `codebase run check` runs `[workflows.check]` as one graph. Every exit criterion of the Codebase side is met; what is left is Forgeron's switch (its `bun run check` and pre-push through `codebase run check`, and the removal of `.prototools`, `.moon/`, `moon.yml`, lefthook and the lock script), a Forgeron mission the owner has not started. `design/06` §14 (ordering between steps, `matrix`, `when`) is not built.

2026-12-01: MIS-0034 is done: the version sources are hardened (bounded `git ls-remote`, no silent drop of a large version, index read in near its size, no `v` after a tag template).

2026-12-01: MIS-0035 is done: `codebase check` reports the workflow problems that only the merge of `extends` shows (exit 2), and the review leftovers of MIS-0033 are closed. The Codebase side of INI-0003 stays complete; Forgeron's switch is still not started (owner's call).

2026-12-01: MIS-0036 is done: every command that loads the contract refuses a workflow problem of the merged contract (exit 2); the owner's delegated decisions on the Bun licence, `LOCALAPPDATA`, build metadata and `github-releases` templates are recorded in the docs and the code.

2026-12-05, status `done`: every exit criterion of the Codebase side has been met since MIS-0033 (2026-11-30) and hardened by MIS-0034 to MIS-0036. What is left is Forgeron's switch (`bun run check` and pre-push through `codebase run check`, removal of `.prototools`, `.moon/`, `moon.yml`, lefthook and the lock script, dogfooding milestone D5 of `design/12`): it is a mission of another repository, which the owner chose not to start. `design/06` §14 (ordering between steps, `matrix`, `when`) was built later by INI-0012.
