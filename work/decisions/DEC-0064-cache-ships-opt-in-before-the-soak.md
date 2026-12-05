+++
id = "DEC-0064"
title = "The local cache ships opt-in, with `explain hash` and `--summarize`, before the soak; it is on by default only after the differential corpus has run clean for eight consecutive weeks"
kind = "process"
status = "superseded"
supersedes = ["DEC-0024"]
affects = ["INI-0004", "INI-0006", "MIS-0054", "MIS-0055", "MIS-0056", "MIS-0057", "design/06", "design/12"]
+++

## Context

DEC-0024 (proposed) recommends "runner first; cache default-on only after 8 clean weeks of differential corpus", and `design/06` §15 adds that until then the cache is `--cache=experimental`. INI-0004 was written with the corpus of 15 repositories as an entry criterion of the whole initiative, so nothing of the cache could ship before the corpus existed. The owner asked on 2026-12-04 to keep the quality gate on turning the cache on by default (the corpus and the soak), but to cut the delivery so that the cache ships disabled by default, usable explicitly, with `explain hash` and `--summarize`, before the soak. No remote cache: that stays INI-0006.

## Options

a. DEC-0024 as INI-0004 read it: no cache code is usable before the corpus exists and the soak is over.
b. The cache ships off by default and can be turned on by the user; the corpus and eight clean weeks gate only the default.
c. The cache ships on by default now.

## Choice

Option b. Accepted on 2026-12-04 by the orchestrator under the owner's delegation for this phase; the owner can reopen it. It answers the question of DEC-0024 with its recommendation kept for the default, which is why it supersedes it.

1. **Off by default.** `codebase run` reads and writes no cache unless the user turns it on, on the command line (`--cache`) or for the machine (`[cache] enabled = true` in `$CODEBASE_HOME/config.toml`). `--no-cache` turns it off for one run whatever the configuration. The contract of a repository and its layers cannot turn it on: before the gate, using a cache is the choice of the person running the command.
2. **Said every time.** A run with the cache on prints one line on standard error at its start: `codebase: the task cache is on (experimental, see docs/cache.md)`.
3. **Usable before the soak**: the key and `codebase explain hash` (MIS-0054), the store, hits, restore and replay (MIS-0055), `--summarize`, `cache stats`, `cache gc` and `cache verify` (MIS-0056). None needs the corpus.
4. **The gate is unchanged for the default**: the differential corpus of at least 15 repositories (MIS-0057) runs weekly; the cache becomes on by default only after it has run clean for eight consecutive weeks. A false hit in weeks 5 to 8 resets the count; two resets keep the cache opt-in and send the question back to the owner (`design/12` §6). The mission that turns it on by default is written when the soak has passed, not before.
5. **Local only.** No network is read or written by the cache; nothing of INI-0006 is started. A record is still the format the remote will carry (DEC-0054).
6. **Generated layers do not turn it on**: the `base` layer's `check.yml` runs `codebase run check` without `--cache` until the default changes.

## Consequences

- INI-0004's entry criteria split: the opt-in missions need INI-0012's graph (DEC-0056), the gate needs the corpus.
- Users who turn the cache on before the gate are told it is experimental, and `cache verify` lets them check it.
- A false hit reported by a user before the gate counts like one found by the corpus: it is a bug, and it resets the soak.

## Revisit

When the soak passes (the mission that turns the cache on by default), or after two resets.
