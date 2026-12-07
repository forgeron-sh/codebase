+++
id = "DLV-0019"
title = "Extensions and presets: a repository lists extensions and applies presets to itself and to its projects"
status = "planned"
goal = "A repository declares `[extensions]`, repository presets and per-project presets that require each other, resolve into the lock and merge key by key, and today's layers are extensions with a preset of the same name."
origin = "human"
initiative = ""
plan = "DEC-0091"
appetite = "4 weeks"
# The missions of a delivery are those whose `delivery` field names it: no list here.
+++

Also planned by DEC-0087 (presets compose and update), as amended by DEC-0091. Builds on DLV-0018 (the vocabulary and the catalogue).

## Exit criteria

- [ ] The contract reads `[extensions]` (name to source), `presets` and `[projects."<pattern>"] presets`; extensions are fetched and recorded in `codebase.lock` like layers today (DEC-0091 §1, §6).
- [ ] Kinds, rules and presets are namespaced by their extension (`ts/app`, `rust/crate`); a project whose presets declare two kinds is an error (DEC-0091 §2, §3).
- [ ] A preset's `requires` resolve with the repository's presets into one deterministic order recorded in the lock; cycles and incompatible versions are refused (DEC-0087 §1).
- [ ] Merge key by key: tables deep, lists append, explicit `!remove`; two presets setting one value with no order between them is an error naming both; `ignore` is reported by `codebase explain` (DEC-0087 §2).
- [ ] `codebase explain <path>` shows, for one project, the extensions, presets, rules and adapters that apply and where each comes from.
- [ ] Repository rules select projects by namespaced kind in `[[deps.rule]]` (for example `ts/app` may not depend on `ts/app`), tested on a fixture repository.
- [ ] An adapter shipped by an extension is refused without fixtures or outside its certified range (DEC-0091 §5).
- [ ] Each official layer is an extension shipping one preset of the same name; a migration moves `extends` to `[extensions]` and `presets`, and `cargo xtask shop` plus a dry run on this repository show no change of meaning.

## Risks

Resolution between presets adds a new class of errors (DEC-0087 risk). Per-project presets add one resolution per project, which may cost time on large repositories: measure `codebase check` before and after on stackforge. The source grammar for a preset inside a subfolder is left to the mission (DEC-0087, consequences).

## Out of scope

Fleet rules between repositories (DLV-0009), guided migration tasks (DLV-0021), an organisation's own extensions beyond one fixture, a registry of extensions.
