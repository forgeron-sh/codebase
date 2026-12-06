+++
id = "TSK-0124"
title = "MIS-0093 leftovers: where a layer sets an engine, selectors not applied, regex not compiled, kinds not lockable"
status = "triage"
priority = ""
source = "NB-0124 (archive/notebook/NB-0124-mis-0093-leftovers.md)"
closed_by = ""
+++

From `work/runs/MIS-0093/report.md`. None blocks the model; each is a choice the next missions on capabilities (MIS-0098, MIS-0099, MIS-0100) should take knowingly.

- **N1.** A layer sets the engine of a capability only through a contract fragment (`rules/<name>/rule.toml`, which parses as a whole contract), because the layer format of DEC-0015 has no other place for contract tables. It works and merges, but "a rule directory that holds a `[capabilities.x]` table" reads oddly. A `contract.toml` at the layer root would be cleaner; it changes the layer format, so it is a decision, not a mission detail.
- **N2.** `selectors` of a capability file are validated (shape) and carried, but `codebase capabilities` does not filter the required capabilities with them: a kind that requires `format` gets a line for every project of the kind. MIS-0099 (`capability-missing`) should decide whether a non-matching project is skipped or an error.
- **N3.** `parse_options` of an engine are strings and a `regex` `pattern` is not compiled: `codebase-contract` has no `regex` dependency and the mission forbids a new one. The compile check belongs where the parser runs (MIS-0092 or MIS-0098), with a test of a bad pattern.
- **N4.** `locked = true` exists on `[capabilities.<name>]` of the repository and of the layers, not on the tables of a kind or a project. A layer cannot lock the choice of a kind.
- **N5.** An overridden locked capability is CBK-0120 (the code of any locked key), a waiver of it CBK-0121, as rules behave; the mission text said CBK-0121 for the override.
- **N6.** An engine named by the contract that no layer defines is shown as `engine does not provide it`, as an engine that exists and lacks the capability. A third status (`unknown engine`) would say it better; the four statuses of the contract were kept.
- **N7.** Codes CBK-0650 to CBK-0655 were taken as a block; MIS-0090, MIS-0091 and MIS-0092 run in parallel and may have chosen numbers too. Check `rg "CBK-065"` before merging the second of them.
- **N8.** `tool` of an engine is checked as a name only. Whether a manifest of that name exists is MIS-0098's check (the lock and `docs/tools.md` know the manifests).
- **N9.** Every command that loads the contract now also reads the `capabilities/` and `engines/` files of the layers (`extends::load_full`): a few small TOML files, nothing when a layer has none. If a layer ever carries hundreds, cache the parsed model.
