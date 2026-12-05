+++
id = "INI-0013"
title = "Git hooks, secret scanning and repository hygiene: one definition for the laptop and CI"
justified_by = ["DEC-0067", "DEC-0068", "DEC-0069", "DEC-0033", "DEC-0056"]
status = "planned"
+++

## Outcome

`codebase hooks install` puts one dispatcher in a repository's git hooks directory. A `commit`, a `commit-msg` and a `push` then run steps of the contract's `[hooks]`, which are workflows: same graph, same cache, same report as `codebase run check`. Staged files are checked as they are in the index, a commit with a secret is stopped before it exists, the hygiene checks of the `pre-commit-hooks` repository are rules of the base layer, and CI proves the hooks would pass with the same text. lefthook, husky, pre-commit and a standalone gitleaks are no longer needed in a repository that uses Codebase. The design is `design/16` and `design/17`.

## Why

The owner asked on 2026-12-05 for a hook system that replaces pre-commit and absorbs tools like gitleaks, as part of making Codebase the one tool for a repository's infrastructure. Everything a hook needs exists apart from the dispatcher and the staged scope: `check --staged`, `commit-msg`, workflows, `--affected`, the cache and its stat cache, pinned tools. Forgeron's `lefthook.yml`, `commitlint.config.js` and `scripts/pre-push.sh` are the first things to delete (`design/02` section 4).

## Entry criteria

INI-0012 done (it is). DEC-0067 to DEC-0069 accepted (2026-12-05). The cache is on by default (DEC-0066, it is). MIS-0068 and MIS-0071 have no dependency and start at once; MIS-0069 onward use the capabilities of INI-0015 (MIS-0079 and MIS-0080 done) for steps that are capabilities, and the task and workflow steps it needs exist already.

## Exit criteria

1. On this repository, `codebase hooks install` then a commit and a push run the hooks; an empty hook (dispatcher, contract load, plan, no step) takes under 300 ms on the three systems, or the mission says what it measured and what it did about it (MIS-0068 spike S1).
2. Install refuses over a hook it does not own, chains it on request, and `uninstall` restores the state before install, on lefthook, husky and pre-commit setups and in a linked worktree (MIS-0068).
3. A partially staged file is checked as staged for file-wise steps; a whole-project step that saw unstaged changes says so; the working tree is never stashed or rewritten; a fixer re-stages only a file with no unstaged hunk (MIS-0069).
4. A pre-commit run of a warm repository stays within its `budget`: median under 1 s and 95th percentile under 5 s on the corpus (MIS-0070).
5. A staged secret, a pushed secret and a secret in a commit message are each reported with a fix text and no value, by the pinned `secrets` tool of the base layer; a waiver of the contract silences one finding until its expiry (MIS-0072).
6. The hygiene rules of `design/17` section 8 have fixtures and findings in the rule self-test (MIS-0071).
7. CI runs the hook steps over the range of a pull request, and a hook step that CI would not run is a finding (`hooks-subset-of-ci`) (MIS-0073).
8. This repository and the generated `check.yml` use it, and `docs/hooks.md` documents every code (MIS-0073).

## Effort

About 5 to 7 weeks (estimate): six missions, each a coder session and one review. MIS-0071 can run beside MIS-0069 and MIS-0070.

## Missions (proposed, to be written as contracts when DEC-0067 is accepted)

| Mission | What | Depends on | Risk |
| --- | --- | --- | --- |
| MIS-0068 | dispatcher, `hooks install/uninstall/status`, coexistence, worktrees, spike S1 (empty hook cost), `commit-msg` and `check --staged` as the first two hooks, dogfood on this repository | none | T2 |
| MIS-0069 | `[hooks.<event>]` as workflows, hook context (`hook`, `staged` in CEL), `scope`, `{files}` and the task `staged` variant, capability steps, snapshot of the index, `fix = "restage"` | MIS-0068, MIS-0080 | T2 |
| MIS-0070 | pre-push (refs on stdin, `--affected --base`), `budget`, `hooks stats`, `CODEBASE_SKIP` and the hook log, `hooks run --all-files` and `--from --to` | MIS-0069 | T1 |
| MIS-0071 | hygiene rules and primitives (`max_size`, `forbids_content`), `protect-branch`, `signed-off`, base layer release | MIS-0003 (done) | T1 |
| MIS-0072 | `secrets` capability, gitleaks engine and manifest in `registry/tools`, staged, push and message modes, waivers and baseline, spike on Betterleaks | MIS-0069, MIS-0071 | T2 |
| MIS-0073 | `hooks-subset-of-ci`, the layers and generated CI use hooks, `docs/hooks.md`, Forgeron migration notes, `post-checkout` and `post-merge` running `setup` | MIS-0070, MIS-0072 | T1 |

Numbers continue after the last file of `work/missions/` on 2026-12-05 (MIS-0067); check origin before writing a contract, parallel threads have collided on numbers before.

## Out of scope

Server-side hooks, a catalogue of third-party hooks, a daemon (DEC-0021), importers from lefthook, husky and pre-commit (INI-0005), live verification of secrets, rewriting history, a stash of the working tree.

## Log

- 2026-12-05, design thread: DEC-0067 to DEC-0069 accepted by the owner's delegation; MIS-0068 and MIS-0071 written `ready`. Hook steps become capabilities after INI-0015 (`design/19`).
- 2026-12-05, design thread: created as `planned` with the design (`design/16`, `design/17`) and DEC-0067 to DEC-0069 `proposed`. Questions for the owner are at the end of `design/17`.
