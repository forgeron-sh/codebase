+++
id = "DEC-0090"
title = "Agents produce, Codebase proves: every finding and every migration is a work order with its proof, served through the CLI"
status = "accepted"
kind = "product"
gain = "Work that was too costly to do by hand (adapters, rule maps, migrations, fleet fixes, presets extracted from a repository) becomes cheap, while every verdict stays reproducible, offline and immune to instructions hidden in repository content."
risk = "Briefs that are vague or proofs that are weak make agents produce work that passes without being right; the CLI's JSON becomes an interface to keep stable."
size = "M"
size_means = "A brief for each finding and each migration task in `--json` output, and a `codebase brief` command; the rest is a rule for future missions, not code."
review_if = "Agents regularly produce changes that pass their proof but are wrong, or a verdict needs judgement no deterministic check can give."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

The owner asked on 2026-12-07 whether, since agents cost little, Codebase should hand as much as possible to them, and stated that agents use Codebase through its CLI, not through MCP. DEC-0034 (proposed, not accepted) planned an MCP surface for agents, and `design/19` §9 ranks MCP second after the CLI. DEC-0044 (accepted) already sets that Codebase never calls a model and hands work to the user's agent through files.

The cost of tokens is not the main limit. A `check` must give the same verdict on the same commit years later; a hook runs in a fraction of a second offline without a key; repository content can carry instructions aimed at a model, so a gate that a model decides can be talked out of its verdict. Agents also make cheap the production of deterministic artefacts that were expensive: adapters and their fixtures (DEC-0083), rule maps (DEC-0085), fixtures ported from release-please (DEC-0088), migrations (DEC-0089), a preset extracted from an existing repository.

## Decision

1. **Agents produce, Codebase proves.** Anything that makes something (code, adapters, rule maps, fixtures, migrations, documentation, release notes, fixes) may be done by an agent. Anything that decides whether it is right (`check`, the verdict of a duty, the CI gate, version resolution and the lock, the acceptance of a decision, publishing and deploying) stays deterministic in Codebase or with a person. A review by a model may report findings like a human review; it never replaces a proof and never unblocks a merge alone.
2. **Every finding is a work order.** Each finding and each migration task carries a brief: what, where, why, the files an agent may edit, and the proof that will say it is done (the rule, duty or check to run). It is part of `--json` output, and `codebase brief [--fleet]` prints the open work orders as files an orchestrator can hand to agents.
3. **The CLI is the agent interface.** Agents use the same commands as people, with `--json` and the guides Codebase writes under `.codebase/`. Codebase ships no MCP server; DEC-0034 is to be rejected or superseded by the owner.
4. **Codebase calls no model** (DEC-0044 stands).

## Options set aside

- **Let a model decide verdicts** (a check that asks "is this right?"): not reproducible, needs network and a key in hooks and CI, and exposed to prompt injection from repository content.
- **An MCP server for agents (DEC-0034)**: a second interface to keep in step with the CLI, for agents that already run commands.
- **Keep agents out of Codebase's design**: leaves the cheapest way to build the catalogue, the rule maps and the migrations unused.

## Consequences

Findings gain a `brief` field; the diagnostic's `fix_text` becomes part of it. Missions that build adapters, rule maps or ported fixtures may be run by agents and are judged by their fixtures. `design/19` §9 loses its MCP item when this is accepted.

## Delta

- `+ CNV-0009` Agents produce, Codebase proves: verdicts, versions, the lock, decisions, publishing and deploying are never decided by a model.
- `+ CNV-0010` The CLI with `--json` and the guides under `.codebase/` is the agent interface; no MCP server.
- `+ FEAT-0005` Work orders: every finding and migration task carries a brief with its proof; `codebase brief [--fleet]`. Status: proposed.
