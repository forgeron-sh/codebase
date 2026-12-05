# The examples

`examples/shop` and `examples/shop-rust` are repositories that Codebase built, then broke on purpose. They are the proof of the whole loop (MIS-0008) and the fixtures of the update work to come.

## Never edit them by hand

`cargo xtask shop` writes both. It runs what a developer runs:

```text
codebase new shop --shape polyglot-monorepo --layer ts --layer rust --policy path:<this repository> --answers xtask/shop/shop/answers.toml
codebase add app storefront     (then admin, api)
codebase add package catalog    (then ui)
codebase add crate pricing
```

then appends the contract of the shop (`xtask/shop/shop/contract.toml`) and copies what only the owner of a shop writes (`xtask/shop/shop/overlay/`: the documentation, the manifests with their dependencies, the small TypeScript and Rust sources). `cargo xtask shop --check` generates again in a temporary directory and fails when the committed tree differs, so the examples cannot drift from the layers: change a layer, run `cargo xtask shop`, commit the diff.

`codebase new` records a `path:` layer source relative to the repository it makes (MIS-0045), here a temporary directory, so the path leads from there to this tree. The script rewrites it to `path:../../layers/<name>` (and the hash of `codebase.toml` in `.codebase/answers.toml`), so the committed example holds no path of the machine that generated it. For the same reason `codebase check` must run inside `examples/shop` with this repository around it: the layers are the ones of the tree.

## The contract of the shop

- Kinds by glob: `apps/*`, `packages/*`, `crates/*`.
- An app is never depended on (layer `ts`). The storefront depends on the catalog and the UI only. The pricing crate is depended on by the API only, through an edge declared in `codebase.toml` because no manifest can state it between TypeScript and Rust. That rule is locked.
- `packages/ui` is MIT, the rest Apache-2.0. Versions are exact. Toolchains are pinned (`rust-toolchain.toml`, `.nvmrc`). Every project is mentioned in `docs/ARCHITECTURE.md`. A project that matches no kind is a warning (`classify = "all"`).
- Imports between apps are a delegate rule on dependency-cruiser, the secret scan a delegate rule on gitleaks: both run with `codebase check --delegates`.

## The twelve violations

`tests/fixtures/shop-violations/<name>/case.toml` holds a small patch (`[[break]]`) and the printed fix (`[[fix]]`); `tests/expect/shop/<name>.json` holds the findings, written by hand. `cargo nextest run -p codebase --test shop_violations` applies each patch to a temporary copy, compares the findings byte for byte, applies the fix and checks that the shop is green again.

| Case | What it breaks |
| --- | --- |
| `app-imported-by-a-package` | `packages/ui` depends on `apps/api` |
| `storefront-depends-on-admin` | the storefront depends on the back office |
| `missing-readme` | a package without `README.md` |
| `project-missing-from-architecture` | a project absent from `docs/ARCHITECTURE.md` |
| `wrong-licence` | a folder with its own licence declares another |
| `caret-version-in-an-app` | `^19.1.0` in an app |
| `unpinned-rust-toolchain` | `channel = "stable"` |
| `unclassified-directory` | a manifest that no kind claims |
| `expired-waiver` | a waiver that ended before the day of the check |
| `waiver-on-a-locked-rule` | a waiver of a locked rule: the contract is refused (exit 2) |
| `committed-env-file` | a `.env` under version control |
| `bad-commit-message` | a message that is not a Conventional Commit (`commit-msg`, after a conform `check --staged`) |
