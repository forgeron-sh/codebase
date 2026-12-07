+++
id = "DEC-0092"
title = "Generated files do not count when deciding whether two missions overlap, and a layer's version moves once per delivery, not once per mission"
status = "accepted"
kind = "process"
gain = "Missions that add engines to different layers can run in parallel. Today every one of them bumps a layer, regenerates `examples/` and the lock, and so overlaps every other."
risk = "A branch merged after another must regenerate `examples/` and `codebase.lock` and may meet a conflict there. Between two releases, a layer's content changes under the same version, so `codebase update` cannot tell two states of it apart."
size = "S"
size_means = "A section of `work/README.md`, one step in the closing of a delivery, and the orchestrator's overlap test; no code."
review_if = "A merge leaves `examples/` or the lock wrong on `main`, or a repository on a path layer misses an update because the version did not move."
from = "human"
superseded_by = ""
amended_by = []
+++

## Context

The owner accepted this decision on 2026-12-07.

The owner asked on 2026-12-07 how missions could be resolved faster. MIS-0100 took about 55 minutes from launch to merge. Two facts limit the next missions of DLV-0015:

- **Shared generated files.** Every mission that adds an engine changes a layer, bumps its version and its CHANGELOG, regenerates `examples/` (`cargo xtask shop`) and the lock, and edits the tests that name the version (TSK-0135). The `touches` of those missions therefore overlap, and `nf-orchestrate` runs them one after the other: MIS-0103, MIS-0101, MIS-0105 and MIS-0104 cannot run side by side.
- **A regenerable conflict.** `examples/` and `codebase.lock` are generated: a conflict in them is resolved by running the generator again on the merged tree, not by reading the diff.

The rules in question come from `nf-orchestrate` (overlap means one path equal to, or a prefix of, the other) and from the habit of each mission bumping the layer it changes.

## Decision

1. **Generated files are not `touches` for the overlap test.** `examples/`, `codebase.lock` and the `codebase.lock` files under `examples/` are left out when the orchestrator compares the `touches` of two missions. A mission still regenerates them and commits the result.
2. **Regenerate after each merge.** After a mission is merged, each running branch merges `main` before its next push and runs `cargo xtask shop` and `codebase lock` again. A conflict in a generated file is resolved by regenerating, never by hand.
3. **One version per delivery.** A mission that changes a layer adds its entry under `## Unreleased` in the layer's CHANGELOG and does not change `version`. The closing of the delivery (`nf-plan`, "End a delivery") moves each changed layer to its next minor version, turns `Unreleased` into that version, and regenerates. A mission may still bump the version when a repository outside this one must receive the change before the delivery ends; its report says why.

## Options set aside

- **Keep one bump per mission.** Every mission of a layer stays serial, and each one edits the tests that name the version until TSK-0135 is done.
- **Let the orchestrator ignore overlaps freely.** Real conflicts in code and docs would surface at merge time, after the agents' time is spent.
- **Generate `examples/` in CI only.** `docs/examples.md` requires them committed and checked, so that a reader sees what a layer produces. That is a larger change.

## Consequences

MIS-0101 (ts layer) and MIS-0103 (rust layer) could have run side by side. `docs/capabilities.md` stays a shared file, and missions that both edit it still overlap. When accepted, `work/README.md` gets the rules above, and the next mission contracts list generated files without counting them.

## Delta

None: process only, recorded in `work/README.md` when accepted.
