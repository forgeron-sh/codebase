+++
id = "TSK-0046"
title = "MIS-0029 review leftovers: lock stability test, the Windows strict narrowing, a changed exit code"
status = "triage"
priority = ""
source = "NB-0046 (archive/notebook/NB-0046-mis-0029-review-leftovers.md)"
closed_by = ""
+++

From the review of MIS-0029 (`work/runs/MIS-0029/review.md`).

- `crates/codebase/tests/registry.rs` was reformatted by rustfmt in 2df8e10, after its own commit; no assertion changed, the report does not name it.
- The J2 test checks the contract byte for byte and that no lock is written, but not that an existing `codebase.lock` stays byte-identical when `tool add` refuses. The review's attack shows it holds; a regression test is cheap.
- `crates/codebase/tests/node_real.rs` asserts that `exec --strict -- node` aborts on Windows. N5 of the contract names only `npm`/`npx` as `.cmd` files; the owner should confirm that narrowing `node` under `--strict` is within it. The `cfg!(windows)` branch goes once NB-0033/NB-0045 (`SystemRoot`/`WINDIR` missing from the `--strict` allowlist) is fixed.
- `tool add` of a tool already pinned and locked whose manifest has a `tar.xz` artifact used to exit 0 ("nothing written") and now exits 1 with CBK-0490. `docs/cli.md` does not say so.
- Node 26 no longer bundles corepack (`registry/tools/README.md` says so): a pnpm or yarn manifest is its own tool.
