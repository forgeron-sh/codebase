+++
id = "DLV-0018"
title = "Duties and adapters: the model speaks the accepted vocabulary and every tool runs through one certified catalogue"
status = "planned"
goal = "Every duty of a project runs through a certified adapter of `adapters/`, named in the words of DEC-0082, with its result in its family's form."
origin = "human"
initiative = ""
plan = "DEC-0083"
appetite = "3 weeks"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

Also planned by DEC-0082 (vocabulary) and DEC-0084 (one result form per family). Starts when DLV-0015 is `done`: it moves what DLV-0015 builds, it does not rebuild it.

## Exit criteria

- [ ] The contract, the schemas, the commands and the messages say duty, adapter, tool, result and policy; `capability`, `engine` and `layer` keys are still read for one minor release with a warning naming the new key (DEC-0082).
- [ ] `layers/*/engines/` and `layers/base/capabilities/` have moved to `adapters/<tool>.toml` and the duty definitions, each adapter with its fixtures and a certified range of tool versions; CI runs the fixtures against the real pinned tool on the three systems (DEC-0083).
- [ ] `codebase duties` shows, for each duty of each project, the adapter, its certified range and whether the pinned tool is inside it; a pinned tool outside the range is reported.
- [ ] An adapter outside the catalogue is accepted only through `adapter_file`, and `codebase explain` reports it.
- [ ] Each duty's contract names its family; the adapters of the code family produce `codebase-diagnostic/1` and SARIF 2.1.0, with no change to the existing outputs (DEC-0084).
- [ ] `cargo xtask shop` regenerates `examples/` with no change of meaning, only renamed keys.

## Risks

The rename touches every layer, schema and example at once: keep it one mission with aliases, before any new duty. The certified ranges may be too narrow for the tools pinned in our repositories; widen them with fixtures, never by hand.

## Out of scope

Extensions shipping their own adapters (DLV-0019), rule maps and `duty switch` (DLV-0020), result forms of the other families (added with the first duty that needs them), first-party adapters.
