# MIS-0017 report (the shop from v1.0.0 to v2.0.0)

Written by the orchestrator from the coder's final message: the coder's session could not create this file. Nothing below was re-verified by the orchestrator. The coder set the mission `blocked` on the J3 point below; the owner's reading is in the mission's Log and the status is back to `review`.

Branch `claude/mis-0017-shop-update`, commit `292dbbf`, from ff6d7f2. All files are inside `touches`; Codebase and the xtask are unchanged.

## Checks reported by the coder (Linux only; the disk had 52 GB free before building)

- `update_shop`: 6 passed (`clean`, `conflicting`, three `agent` tests and a docs test).
- Workspace: 609 passed, 7 skipped.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo xtask shop --check` and `cargo run -p codebase --locked -- check --strict`: all exit 0.
- Not run: macOS and Windows; the CI runs of `update_shop` on those systems have to be read on the PR.

## Deviation in J3

The contract says that after each refusal `--abort` restores the tree. For the agent that also edits `README.md`, `--abort` exits 0 but leaves that edit and prints `Not part of the update, left as they are: M README.md`. This is deliberate in MIS-0015 (`crates/codebase/src/pending.rs`). The coder changed neither `--abort` nor the contract. The test asserts what happens: exit 1 naming `README.md`, `--abort` exit 0 with that message, then `git checkout -- README.md` and the rest of the tree is byte-identical; a comment points to the Log. The marker agent is not affected (`check.yml` belongs to the update), and `--abort` after the conflicting update is byte-identical.

## What was built

- `crates/codebase/tests/update_shop.rs` and `crates/codebase/tests/support/shop_update.rs`: they build the git policy with v1.0.0 and v2.0.0 and generate the shop with the steps of `cargo xtask shop` using `git:<policy>@v1.0.0`.
- `tests/fixtures/update/shop-v2/`, the change set: `base` 1.1.0 adds the question `ci_timeout`, the file `dependabot.yml` and a `scripts` patch of `package.json`; `ts` 2.0.0 adds the `.gitignore` block, `CHANGELOG.md.j2` in the app and package kind templates, and two `json_set` migrations on `tsconfig.base.json` (one `before`, one `after`); each changed layer has a `CHANGELOG.md`; `layers/ts/migrations/README.md` is deleted.
- `tests/fixtures/update/shop-resolution/`: the scripted agent's resolutions, in `.github/workflows/check.yml`, `package.json` and `tsconfig.base.json`.
- `tests/expect/update/shop-clean.txt`, `tests/expect/update/shop-conflict.txt`, `tests/golden/update/shop/GUIDE.md`.
- `docs/update.md`, with the transcripts; a test checks that they are the expected outputs.
- The Log of the mission records the three decisions, the results, the deviation, and J4: INI-0002's seven exit criteria with their evidence.

## The three points of the owner's decision

1. The `package.json` patch works: a clean update gives `merged package.json (local + upstream, no conflict)`, and a local edit of `scripts.check` conflicts by key.
2. J1 compares every seeded file with v1.0.0 except `package.json`, `tsconfig.base.json`, `codebase.toml` and the bookkeeping files; those are asserted separately.
3. No migration touches a conflicted file, so the paths of `NB-0003` and `NB-0005` are not exercised.

## Observations, not blocking

- The first line of an update prints `rust 1.0.0 → 1.0.0`, while the guide says `rust 1.0.0 (unchanged)` and `check-update` lists only `base` and `ts`.
- A kind template change reaches existing projects only through new files: a changed template file stays `kept` because it is seeded, so the shop's "kind template change" is the new `CHANGELOG.md.j2`.
- The `layer.toml` files of `base` and `ts` in `shop-v2/` are full copies and will not follow if the official layers change later.
