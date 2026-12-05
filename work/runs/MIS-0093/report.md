# MIS-0093 report (coder)

## What was built

- **Files of a layer.** `capabilities/<name>.toml` and `engines/<name>.toml` (`schema = 1`), as typed values in `crates/codebase-contract/src/capability.rs`: `parse_capability`, `parse_engine` (what a file alone can say: unknown keys with the closest key, placeholders `{files}`, `{project}`, `{config}` with `{{` `}}` as literal braces, the parser list and the options each needs, the certified range, a table for each provided capability) and `check_engine` (what needs the capabilities: a `provides` no layer defines, a mode the capability does not allow). Two generated schemas, `schema/codebase-capability-1.json` and `schema/codebase-engine-1.json`, and an example generator for each.
- **The contract.** `[capabilities.<name>]` (`engine`, `prefer`, `settings`, `native`, `native_file`, `locked`) on the repository and on a kind, `requires_capabilities` on a kind, `[project."x".capabilities.<name>]` with the same keys and the waiver (`waive`, `expires`, `owner`, DEC-0017). An `engine` list is CBK-0654. `capability_name_problems` reports a name no layer defines (CBK-0650, with the closest known one and the line when the name is in `codebase.toml`). `schema/codebase-1.json` regenerated; an existing contract serialises as before (empty tables are skipped).
- **Merge.** Deep merge by key (nothing to add); a locked capability that a later text changes is CBK-0120, a waiver of a locked capability CBK-0121.
- **Resolution.** `crates/codebase-contract/src/resolve.rs`: `resolve(capability, model, levels, today)` gives the engine, the level that decided and the status; the report types `codebase-capabilities/1` with `schema/codebase-capabilities-1.json`.
- **Layers and the command.** `crates/codebase/src/capabilities.rs`: the files of the layers become a model (a later layer replaces a file of the same name), problems are printed against the layer file and exit 2, and `check_merged` is called by `extends::load_full`, so the name check is a contract error of every command that loads the contract, as the workflow check is. `codebase capabilities [--project <id>] [--json] [--today <date>]`, `docs/capabilities.md`, a section in `docs/cli.md`. A fixture layer `tests/fixtures/capabilities/fixture-caps` (two capabilities, `fmt-a` and `fmt-b` for `format`, `lint-a`).

## Milestones and checks

| Id | Check | Result |
| --- | --- | --- |
| J1 | `cargo test -p codebase-contract --test capabilities --test json_schema` (19 tests on the two files, 3 on the schemas) | pass |
| J2 | same test file, the contract section (10 tests): sections, requirements, waivers (no expiry, no owner, past, over the maximum, policy limit), unknown name with suggestion, locked capability, empty tables not serialised; `the_committed_schema_is_the_generated_one` | pass |
| J3 | `cargo test -p codebase --test capabilities_cli` (12 tests): one test per level of the order (project, kind, repository, layers with the order of `extends` swapped, recommended), `engine = "recommended"`, locked capability (exit 2, CBK-0120), unknown name for `capabilities`, `check` and `plan` (exit 2, CBK-0650, the line), bad file of a layer, replacement by a later layer, nothing written | pass |
| J4 | same file (8 more): golden table and golden JSON validated against `schema/codebase-capabilities-1.json`, schema in step, `--project`, an expired waiver, exit 2 on an invalid contract with nothing on standard output, the empty case, `codebase check --strict` on this repository exits 0 | pass |

`cargo nextest` is not installed here: `cargo test -p <crate> --test <name>` was used. Targeted runs: `codebase-contract` (all tests) and `codebase` `capabilities_cli`. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean. The workspace tests are the gate's.

## Where the contract left room

- **The `layers` level.** A layer decides through a contract fragment (`rules/<name>/rule.toml`), the one way a layer contributes contract tables today; no change to the layer format. Among layers the last of `extends` decides (a later layer overrides an earlier one, DEC-0016), which is how I read "the layers in `extends` order"; a test swaps two layers.
- **The kind level** needed a table: `[kinds.<kind>.capabilities.<name>]` has the keys of the repository's table.
- **Locked.** `locked = true` on a `[capabilities.<name>]` of a layer or the repository; overriding it is CBK-0120 and waiving it CBK-0121, as for rules (the mission text said CBK-0121 for the override: NB-0124 N5).
- **Status of an unknown engine.** An engine named but defined by no layer is `engine does not provide it`.
- **A waiver that is over** is not an error of the contract (as for a rule's waiver: it is a finding of the run); the table shows the engine's status followed by `(waiver expired <date>)`.
- **Codes.** CBK-0650 to CBK-0655 (a block that continues the contract's family), listed once in `docs/capabilities.md`.
- **Unknown project** for `--project` is exit 1, not 0: it is not a state of the contract.
- **Test order.** The `codebase capabilities` command was written with J3 (the layers cannot be tested without it), so the J4 tests were green when written; they pin its output, its JSON and its exit codes.

## What I could not do

- Nothing in the contract was blocked. Left over, in `work/notebook/NB-0124-mis-0093-leftovers.md`: where a layer sets an engine, the selectors not applied, the regex not compiled (no `regex` dependency in the contract crate), kinds not lockable, code numbers shared with parallel missions.
- `cargo xtask shop` was not needed: no `shapes/` or `layers/` file changed. The `examples/` are untouched.
