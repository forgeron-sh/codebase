+++
id = "MIS-0011"
title = "The merge per ownership mode: managed, regions, seeded, patch, and the two-way fallback"
initiative = "INI-0002"
status = "done"
depends_on = ["MIS-0009", "MIS-0010"]
decided = ["DEC-0014", "DEC-0048"]
touches = ["crates/codebase-update/", "crates/codebase-template/", "tests/fixtures/update/"]
risk = "T1"
needs_owner = []
+++

## Objective

A pure function takes the plan and the inputs of MIS-0009 and a conflict style, and returns the new content of every path (or its removal) and one **outcome** per path: `created`, `updated`, `merged`, `conflict`, `kept`, `deleted` or `unchanged`, with the reason and, for a conflict, its kind and line ranges or keys. Each ownership mode of `design/04` §7 is handled as §5.2 says.

## Why

Ownership is what makes Codebase's update safer than Copier's: it decides whether a file is merged at all (DEC-0014). Kept pure, the whole behaviour is testable without a disk, and the command (MIS-0012) only writes what this returns.

## Constraints

- `managed`: the three-way merge of MIS-0010 on the whole file (patches of other layers are already part of `o` and `n`, MIS-0006).
- `regions` (line-set files and `AGENTS.md`, `design/04` §4): the text outside regions is `w`'s, untouched. Each region of a layer (`# >>> codebase:<layer>` / `# <<< codebase:<layer>`, `<!-- codebase:begin <id> -->` / `<!-- codebase:end -->`) is merged three-way on its body. A region new in `n` is inserted where `merge_regions` of `codebase-template` puts it. A region removed in `n` is removed when its body in `w` equals `o`'s, otherwise it is a conflict. A region whose markers are missing in `w` while `o` and `n` have it is a conflict (the user removed it on purpose or by mistake; never re-add it silently). Regions that no layer writes (other tools') are kept byte for byte.
- `seeded`: created when `o` and `w` are both absent; in every other case kept as `w` is, even when `n` changed (outcome `kept`, reason `seeded`). A seeded file that `n` no longer produces is kept.
- Structured patches (the `patches` of the lock, on `patch`-only files and on `seeded` files that layers patch): per key. Value in `w` equal to `o`'s: set `n`'s value (format-preserving, DEC-0048). Value in `w` different from `o`'s and `n`'s equal to `o`'s: keep. Both changed differently: a conflict on that key, the file keeps `w`'s value, the outcome names the key path, `w`'s and `n`'s values. A key new in `n`: set. A key the new layers no longer patch: removed when `w`'s value equals `o`'s, otherwise kept and reported. Other keys, comments and order are kept byte for byte. TOML and JSON. A `managed` file with patches is merged as text (first point).
- Two-way fallback (plan action `two-way`, `design/04` §5.4): `w` whose hash equals the recorded hash takes `n`; otherwise a conflict of kind `no-base`, with `w` and `n` both available to the caller and the `CBK-0412` diagnostic attached.
- File-level conflicts of MIS-0009's plan (`conflict-add`, `conflict-delete`, `conflict-modify-deleted`) and binary conflicts become `conflict` outcomes with their kind; with the styles `ours` and `theirs` they resolve to `w` and `n`.
- The conflict style (`markers`, `rej`, `ours`, `theirs`) is passed through to the text merge; `rej` returns the `.rej` content per path, the caller writes it.
- Outcomes are sorted by path; the whole result is deterministic. No I/O, no clock.

## Spikes

None (the merge engine is settled by MIS-0010, format-preserving edits by DEC-0048).

## Out of scope

Writing to disk, the lock and the answers, labels and messages (MIS-0012). Migrations (MIS-0013). Moving a file between ownership modes when a layer changes a file's ownership: it is reported as a conflict of kind `ownership-changed` and kept as `w`; handling it better waits for a real case.

## Context

`design/04` §4, §5.2, §5.4, §7; DEC-0048; `crates/codebase-template/src/regions.rs`, `patch.rs`, the Log of MIS-0006 (how regions and patches are composed); MIS-0009 (the plan) and MIS-0010 (the merge).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | each ownership mode behaves as specified | `cargo nextest run -p codebase-update --test ownership`: `managed`, one test per file-level case and one with a line conflict; `regions`, a local edit outside the regions kept, an upstream change inside a region taken, a change of the same region on both sides giving markers inside that region only, a new layer's region inserted, a removed region removed (untouched) and in conflict (edited), missing markers in `w` as a conflict, a foreign region kept byte for byte; `seeded`, the create case, the keep case with `n` changed, the case `n` absent; patches in TOML and JSON, the four key cases with every other line of the file unchanged byte for byte; the two `two-way` cases; `ours` and `theirs` resolving every conflict kind; a change of ownership reported as `ownership-changed` |
| J2 | the outcomes of a whole update are stable | `cargo nextest run -p codebase-update --test outcomes`: the fixture policy of MIS-0009 from v1.0.0 to v2.0.0 with three local edits (one outside a region, one in a managed file that upstream also changes, one patch key) gives an outcome list equal to an insta snapshot, the same when computed twice, with exactly two conflicts |

## Stop when

A case of the fixtures needs a rule that `design/04` §5.2 and §7 do not give and that this contract does not settle: write it in the Log and ask the owner.

## Log
- 2026-11-23, milestones. The checks of J1 (`tests/ownership.rs`, 42 tests) and J2 (`tests/outcomes.rs`, 6 tests and a hand-written insta snapshot) were written by hand and committed first (e278049), the code after. No frozen expectation was wrong: all passed on the first run. Two non-semantic edits to the frozen files: `cargo fmt` reformatted them (whitespace only), and the helper `conflict()` of `ownership.rs` got `#[expect(clippy::expect_used)]` because `allow-expect-in-tests` does not cover helpers outside `#[test]` functions. No assertion changed.
- Where the code is. `codebase-update`: `outcome.rs` (types), `ownership.rs` (`merge_file` for one path, `merge_update` for a plan), `regions.rs`; `Entry` gained `patches`. `codebase-template`: `merge_keys` (per key three-way merge of TOML with `toml_edit`, JSON with `jsonc-parser`, so the bans of `deny.toml` still hold), `PatchFormat`, and `PatchRecord.format`.
- Interpretations, for the owner to confirm. (1) Under `ours` and `theirs` an outcome stays `conflict` with `resolved = Some(side)`, so a caller can tell what was decided for it; MIS-0012 chooses what to count. (2) A region whose markers are missing in `w` is a conflict whenever `o` and `n` have it, even if upstream did not change it, as the contract says literally; it will conflict on every update until the user restores the markers, a rule that could be relaxed to "only when upstream changed it". (3) File-level plan conflicts (`conflict-add`, and so on) apply to `regions` files as well as `managed` ones (no region-wise add); `conflict-add` writes git's add/add markers. For `patch` files `conflict-add` and `conflict-delete` are merged per key. (4) Patch values are compared per leaf (a table is walked, an array or a scalar is one value, comments and spacing ignored). A key gone upstream and edited locally is kept and listed in `kept_keys`, not a conflict. A seeded file that `n` no longer produces is kept whole, its patches are not removed. (5) A patch or regions file that does not parse as its format is a conflict of kind `unreadable`, left alone. (6) With several conflicts of different kinds in one regions file the outcome has the kind of the first, and `regions` lists all ids. (7) The recorded hash for a `two-way` file is read from `answers.toml` (`files`, then projects); a file never recorded and absent locally is created. `CBK-0412` is attached to every two-way outcome. (8) A change of ownership between `o` and `n` is a conflict whatever the content, even when `w`, `o` and `n` are equal. (9) Removing a region removes the blank line that separated it.
- Full battery on Linux (rustc 1.93.0, cargo-nextest 0.9.152, cargo-deny 0.21.0): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `env -u CODEBASE_REQUIRE_DELEGATE_TOOLS cargo nextest run --workspace` (499 passed, 7 skipped: dependency-cruiser, gitleaks and the ignored differential test), `cargo deny check`, `cargo xtask lint-selftest`, `cargo xtask shop --check`, `check --strict` (0 errors, 0 warnings), `rules test tests/fixtures/rules/` (22 rules, 0 failed) all pass. CI of the pull request (head 9c5091d, which holds all the code) ran green on Linux, macOS and Windows: the whole workspace test run, including J1 and J2, the hand-written snapshot and the byte comparison of the merged texts, so the output is identical on the three systems. CI runs dependency-cruiser and gitleaks with the real tools. Still UNVERIFIED: those two tools locally, and CRLF working trees in the per key patch merge (the patch editors are fed the text as it is).
