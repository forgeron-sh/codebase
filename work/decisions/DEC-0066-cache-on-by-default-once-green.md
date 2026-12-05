+++
id = "DEC-0066"
title = "The local cache is on by default as soon as the tests and the differential corpus are green; a user turns it off, a repository can only turn it off"
kind = "product"
status = "accepted"
supersedes = ["DEC-0064"]
affects = ["INI-0004", "MIS-0057", "MIS-0058", "docs/cache.md", "docs/corpus.md", "design/06", "design/12"]
+++

## Context

DEC-0064 shipped the cache opt-in and kept it off by default until the differential corpus (MIS-0057) had run clean for eight consecutive weeks. The first full corpus run on `main` (run 47443920805, 15 repositories, 90 commits) and the run of MIS-0058's branch were clean: 0 false hits, 0 missed affected. The owner decided on 2026-12-05, in chat: no eight-week wait; if the tests pass, the cache is turned on; and it must be possible to turn it off in the settings.

## Choice

1. The cache is **on by default** once the mission that turns it on merges with the workspace tests and the latest corpus run green. No soak count.
2. A user turns it off: `--no-cache` for one run, `[cache] enabled = false` in the machine configuration for all.
3. A repository may turn it **off**, never force it on: a `codebase.toml` setting that disables the cache for the whole repository or for named tasks. A machine where the user turned it off stays off whatever the repository says.
4. The weekly corpus job stays. A false hit or a missed affected on it is a release blocker: the mission that fixes it is the next one run, and until it merges the default is off again if the owner asks.
5. `explain hash`, `--summarize`, `stats`, `gc` and `verify` stay as DEC-0064 shipped them.

## Consequences

- `docs/corpus.md` no longer counts weeks for a gate; it says what a red weekly run means.
- `docs/cache.md` documents the default and the three ways to turn it off.
- A mission (INI-0004) writes the change; it is the next cache mission after MIS-0058.
