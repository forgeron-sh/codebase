+++
id = "DEC-0048"
title = "Format-preserving edits: toml_edit for TOML, jsonc-parser for JSON"
kind = "tech"
status = "accepted"
supersedes = []
affects = []
+++

## Question

TC-07 (`design/11` §12): how does the `patch` ownership edit a native TOML or JSON file without losing its comments, key order and layout?

## Options

a. Regenerate the file (the baseline).
b. `toml_edit` for TOML.
c. A position-preserving JSON editor: `jsonc-parser` 0.34.0 with the `cst` feature.

## Spike result (MIS-0006, 2026-11-23, Linux x86_64)

Corpus of real manifests that people wrote: 504 TOML files (474 `Cargo.toml.orig` of crates in the local registry cache, which keep the author's comments, 27 `Cargo.toml` of this repository and fixtures, and the `pyproject.toml` of cloned templates) and 480 `package.json` (npm packages installed with `npm install`: eslint, jest, webpack, vite, typescript, @babel/core, rollup, prettier, mocha and their dependencies).

| Measure | toml_edit 0.25.20 | jsonc-parser 0.34.0 (CST) | regenerate (serde_json, key order kept) |
| --- | --- | --- | --- |
| files parsed | 504 of 504 | 480 of 480 | 480 of 480 |
| parse then print, byte-identical | 494 (the other 10 only gain a final newline that the file lacked) | 480 | 371 |
| deep set of a key that did not exist: every original line kept, in order | 504 | 458 (the 22 others are minified one-line files, for which a line check means nothing; all 480 stay valid JSON) | not applicable |
| number of comment lines unchanged after the patch | 504 | not applicable (JSON) | not applicable: regenerating cannot keep comments |
| overwrite of an existing scalar (`package.edition`): every other line unchanged | 504 | not tested | not applicable |
| key order of the original keys kept | yes | 480 | 480 |

Both candidates pass: comments, key order and layout survive. Regenerating changes the layout of 109 of 480 JSON files and cannot keep comments.

## Choice

`toml_edit` for TOML and `jsonc-parser` (feature `cst`) for JSON, both pinned to exact versions in `Cargo.toml`, used only by `codebase-template`. `patch` therefore covers TOML **and** JSON in v0. Licences: MIT or Apache-2.0 for both.

## NOT verified

macOS and Windows. A file with CRLF line endings: `.gitattributes` of a layer sets the line endings of generated files, and the patch edits the text it is given. Edits other than "set a key / deep merge a table or an object" (removing a key, reordering) were not measured.

## Reversibility and revisit

Reversibility: H, both live behind `crates/codebase-template/src/patch.rs`. Revisit when: an edit beyond set and merge is needed, or a JSON file with comments that `jsonc-parser` mishandles shows up.

## Source

Spike TC-07 of `work/missions/MIS-0006-templates-new-add.md`.
