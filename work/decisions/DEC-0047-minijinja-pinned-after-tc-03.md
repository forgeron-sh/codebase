+++
id = "DEC-0047"
title = "Template engine: MiniJinja 3.1.0 stays, the Copier compatibility gate is not met"
kind = "tech"
status = "accepted"
supersedes = []
affects = ["DEC-0013"]
+++

## Question

TC-03 (`design/11` §12): which engine renders the layers, and do public Copier templates render unchanged with it?

## Options

a. MiniJinja 3.1.0 (the pick of DEC-0013).
b. Tera 2.4.0.
c. handlebars 6.4.4.

## Spike result (MIS-0006, 2026-11-23, Linux x86_64, release build)

Method. Ten public Copier templates were cloned with `git clone --depth 1` (none is copied into this repository), rendered by Copier 9.19.1 (Python 3.13, `--defaults`, tasks skipped, no `--trust`, a synthetic value for each question without a default) and by a throwaway harness around the engine. The harness follows Copier's rules (`_subdirectory`, `_templates_suffix`, `_exclude`, `_envops` `trim_blocks` and `lstrip_blocks`, rendering of path names, a file whose path renders to an empty segment is skipped, `include` confined to the template root) and gets the answers Copier resolved. "Identical" means every file of Copier's output exists in the harness output with the same bytes. The `.copier-answers.yml` file is Copier's own mechanism and is left out.

| Template | Commit | Result |
| --- | --- | --- |
| pdm-project/copier-pdm | 783a2db0 | identical |
| astrojuanlu/copier-pylib | e64ae112 | identical |
| browniebroke/pypackage-template | d687ce08 | identical |
| albertomh/pycliche | 9fefe1d1 | identical |
| documatt/sphinx-doc-template | 4acb1d3a | identical |
| matagus/django-app-starter | db743151 | identical |
| superlinear-ai/substrate | ad9b9f61 | differs: calls `str.rstrip()` (a Python method) |
| mjun0812/python-copier-template | afe34092 | differs: `strftime` filter (the current date, an Ansible filter Copier adds) |
| serious-scaffold/ss-python | 9222f049 | differs: `pathjoin` function (Ansible, added by Copier), 12 files |
| OCA/oca-addons-repo-template | 447ed6ae | differs: `dict.update()` called inside an expression |

Result: **6 of 10 identical, 7 of 10 with `minijinja-contrib`'s `pycompat` (Python string methods)**. The criterion "at least 8 of 10" is **not met**. Every difference is a feature of Copier's Python environment (Python methods, the Ansible filter pack, the current date), none is a syntax or semantics difference of Jinja itself. A further `softboiler/copier-pipeline` (bb95f275) rendered identically. Four more templates declare `_jinja_extensions` (Python code that Copier refuses without `--trust`): ritwiktiwari/copier-astral, scaffops/copier-python, xonsh/xontrib-template, bosd/uv-forge; no Rust engine can render them. All the templates are MIT licensed.

Other gates, all met by MiniJinja: undefined variables are an error (`UndefinedBehavior::Strict`), the output is a pure function of the template and the answers (map order is fixed by the context, no clock, no environment access), no I/O unless a loader is installed (the harness installs one confined to the template root), and the render time of a whole template (13 to 109 files) was 0.7 to 6 ms, against 50 ms allowed.

Tera 2.4.0, same harness (without `include` loading and without `trim_blocks`/`lstrip_blocks`, which Tera does not have): 4 of 10 identical. Function calls on values, `{% set %}` of attributes and several tags of the templates are rejected. handlebars was not run: it is logic-less and cannot express the conditionals, loops and filters these templates use, so it would render 0 of 10 by construction.

## Choice

**MiniJinja 3.1.0, exact pin `=3.1.0`.** The rule of the mission is to keep MiniJinja unless it fails a gate and another candidate passes; no candidate passes the compatibility gate, and MiniJinja is the closest. The consequence the owner must know: Copier templates do **not** mostly render unchanged. A Copier template that uses only Jinja (loops, conditionals, filters, includes, macros, `set`) renders identically; one that calls Python methods, Copier's Ansible filters or `_jinja_extensions` must be adapted. The design sentence in `design/04` §2 ("their templates mostly render unchanged") should be read with this result: 6 or 7 of 10 in this sample.

`minijinja-contrib` (`pycompat`) is NOT adopted: the contract of the mission limits the host filters to `kebab`, `snake`, `pascal`, `spdx_header`, `toml_quote`, `json_quote` and `semver_major`, and Python methods in layers would tie them to Copier's dialect. The owner may add it later (+1 of 10 in this sample).

## NOT verified

macOS and Windows (the spike ran on Linux only; the rendering code has no platform dependence, and the golden corpus of MIS-0006 J2 runs on the three systems in CI). The sample is ten templates that happen to be Python projects; other ecosystems may differ.

## Reversibility and revisit

Reversibility: M. Revisit when: Copier compatibility becomes a goal of its own (then adopt `pycompat` and the Ansible filters that are deterministic: all but `strftime`), or maintainer risk of MiniJinja materialises. DEC-0013 stays `accepted`; this decision pins its version and records the spike.

## Source

Spike TC-03 of `work/missions/MIS-0006-templates-new-add.md`.
