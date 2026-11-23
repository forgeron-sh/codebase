+++
id = "MIS-0006"
title = "Layers, templates, composition, `new` and `add`"
initiative = "INI-0001"
status = "running"
depends_on = ["MIS-0001", "MIS-0002"]
decided = ["DEC-0013", "DEC-0015", "DEC-0016", "DEC-0031", "DEC-0035"]
touches = ["crates/codebase-template/", "crates/codebase-vcs/", "crates/codebase/", "tests/fixtures/layers/", "tests/golden/", "Cargo.toml", "Cargo.lock"]
risk = "T1"
needs_owner = []
+++

## Objective

`codebase new <dir> --shape <shape> --layer <layer>...` creates a repository from layers, and `codebase add <kind> <name>` adds a project from a kind template. The result passes `codebase check`. Layers are resolved from `path:` and `git:` / `gh:` sources and pinned in `codebase.lock`.

## Why

Creating a conformant repository in one command is half the product (`design/10` §1). The update mission later depends on the rendering being deterministic, so that is built and tested here.

## Constraints

- Layer format, questions, files, ownership, composition semantics follow `design/04` §3, §4, §7, §9 (including the line-set merge, section merge and structured patch cases). Ownership values: `managed`, `regions`, `seeded`, `patch`.
- Rendering is **deterministic**: same layer commit and answers give byte-identical output across Codebase versions and operating systems. No `now()`, no environment access, sorted iteration, strict undefined variables, no `include` outside the layer, host filters limited to `kebab`, `snake`, `pascal`, `spdx_header`, `toml_quote`, `json_quote`, `semver_major`. A golden corpus of rendered layers is checked in under `tests/golden/`.
- `new` asks at most six questions, each with a default; `--defaults` and `--answers <file>` make it non-interactive. It refuses a non-empty directory unless `--into-existing` (adoption itself is a later mission).
- `codebase.lock` records source, tag, commit and tree hash of every layer; a tree hash that no longer matches the tag is refused unless `--accept-moved-tag`. `.codebase/answers.toml` records answers and the hash of every generated file (the update mission needs both).
- `add` registers nothing: kinds are matched by glob. The kind template can carry a fix that adds the project to `docs/ARCHITECTURE.md`.
- `CLAUDE.md` is generated as a real file containing `@AGENTS.md`, not a symlink (DEC-0031).
- Linux, macOS and Windows are all tier 1 for these commands (DEC-0035): paths are normalised, line endings follow `.gitattributes` in the layer.

## Spikes

- **TC-03 template engine.** Baseline: MiniJinja 3.x (current pick). Alternatives: Tera 2, handlebars. Task: render ten public Copier templates unchanged. Pass: strict undefined, deterministic output, no I/O, at least 8 of 10 render identically to Copier's output, render time under 50 ms per layer. Keep MiniJinja unless it fails a gate and another candidate passes; record the result and update DEC-0013.
- **TC-07 format-preserving edits.** Needed for the `patch` ownership. Baseline: regenerate the file. Candidate: `toml_edit` for TOML, a position-preserving editor for JSON. Pass: round-trip of 500 real manifests with comments and key order preserved; if no JSON editor passes, `patch` is limited to TOML in v0 and the Log says so.
- **TC-05 git access** is settled by MIS-0002 and reused here for fetching layers (partial clone of the subdirectory where supported).

## Out of scope

Updating an existing repository (INI-0002). Adoption (`init`). The official layers' content (MIS-0007); this mission tests with small fixture layers.

## Context

`design/04` §1 to §4, §6, §7, §9; `design/10` §1.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | spikes recorded, decisions updated | the Log holds TC-03 and TC-07 results; DEC-0013 stays `accepted` or is replaced |
| J2 | rendering is deterministic and matches the golden corpus | `cargo nextest run -p codebase-template --test golden` (insta); a second test renders twice and, in CI, on three operating systems, and compares bytes |
| J3 | `new` produces a repository that passes its own check | `cargo nextest run -p codebase --test new_cli`: `new --defaults` from a fixture shape, then `codebase check` exits 0, on Linux, macOS and Windows; the lock and answers files contain the recorded hashes |
| J4 | composition and ownership cases behave | `cargo nextest run -p codebase-template --test composition`: one test per row of the `design/04` §4 table, an error for two `managed` producers without `override`, and a moved-tag refusal |
| J5 | `add` creates a conformant project | `cargo nextest run -p codebase --test add_cli`: `add package core --lang ts` passes `check` immediately |

## Stop when

Rendering cannot be made deterministic with the chosen engine. A composition case needs an ownership mode not in the design.

## Log

- 2026-11-23: J1, spikes run first (Linux x86_64, rustc 1.93.0; macOS and Windows not run). TC-03: ten public Copier templates (pdm-project/copier-pdm 783a2db0, astrojuanlu/copier-pylib e64ae112, browniebroke/pypackage-template d687ce08, albertomh/pycliche 9fefe1d1, documatt/sphinx-doc-template 4acb1d3a, matagus/django-app-starter db743151, superlinear-ai/substrate ad9b9f61, mjun0812/python-copier-template afe34092, serious-scaffold/ss-python 9222f049, OCA/oca-addons-repo-template 447ed6ae) cloned with `git clone --depth 1`, rendered by Copier 9.19.1 and by MiniJinja 3.1.0. **6 of 10 identical (7 with `minijinja-contrib` pycompat): the Copier compatibility gate (8 of 10) is NOT met.** The four differences are Copier's Python environment (`str.rstrip`, the Ansible `strftime` and `pathjoin`, `dict.update`), not Jinja. The other gates pass (strict undefined, deterministic, no I/O, 0.7 to 6 ms per template against 50 ms). Tera 2.4.0 renders 4 of 10, handlebars cannot express the templates, so no candidate passes and MiniJinja stays, as the rule of the mission says; DEC-0013 is untouched, the outcome is DEC-0047. The owner should know that Copier templates do not mostly render unchanged (see DEC-0047). Four more templates need `_jinja_extensions` (Python), which Copier itself refuses without `--trust`; they were not run with `--trust` on purpose (it executes the template's code).
- TC-07: 504 real TOML manifests and 480 `package.json`: `toml_edit` 0.25.20 and `jsonc-parser` 0.34.0 (cst) pass (round-trip, comments and order kept), so `patch` covers TOML and JSON in v0. Outcome: DEC-0048. `design/14-decisions-log.md` has the two rows.
