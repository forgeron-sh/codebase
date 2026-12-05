# A release of codebase

A release of `codebase` is a tag of this repository, `vX.Y.Z`, and the GitHub release of that tag with two assets (MIS-0045):

- `codebase-x86_64-unknown-linux-musl`: the binary for Linux on x86-64, static (musl), built from the tag with `cargo build --release --locked`.
- `codebase-x86_64-unknown-linux-musl.sha256`: one line, `<64 lowercase hex>  codebase-x86_64-unknown-linux-musl` (the format of `sha256sum`).

Only the Linux binary is built today (the owner's decision of 2026-12-04); macOS and Windows come later, as other assets of the same release.

The tag is used twice, and that is the point of it:

1. The layers are read at it: `codebase new <dir> --policy gh:forgeron-sh/codebase@vX.Y.Z` records `gh:forgeron-sh/codebase//layers/<layer>@vX.Y.Z` in `extends` and `codebase.lock`, and `codebase check`, `update` and `run` on any clone read the layers from there (`docs/fetch.md`).
2. The generated CI installs the binary of the same tag: the step `Install codebase` of `.github/workflows/check.yml` (layer `base` 1.3.0) downloads the two assets of the first `gh:forgeron-sh/codebase…@<tag>` source of `extends`, checks the SHA-256, and puts the binary on the `PATH` before `codebase check --strict`.

## Cutting a release

A release is the owner's act: nothing in this repository pushes a tag or creates a release.

1. On `main`, with the `ci` run of the commit green, choose the version `vX.Y.Z`. The tag is `v` and three numbers, nothing else (the workflow refuses any other).
2. Push the tag: `git tag vX.Y.Z <commit> && git push origin vX.Y.Z`.
3. `.github/workflows/release.yml` runs on the tag:
   - `build` (permission `contents: read`, the checkout keeps no credential): checks the tag, installs the musl target and `musl-tools`, builds `codebase` for `x86_64-unknown-linux-musl` with `--locked`, checks that the binary is static and runs, runs `codebase check --strict` on the tree with it, writes the asset and its `.sha256` and verifies them with `sha256sum --check`, and uploads both as an artifact.
   - `publish` (permission `contents: write`, the only job that can write): checks nothing out and runs no code of the repository. Its scripts run only the commands of an allowlist (`set`, `test`, `[`, `ls`, `wc`, `sha256sum`, `grep`, `cut`, `printf`, `echo`, `gh release create`), under `bash`, and the job sets no environment but the token and the tag: `xtask/tests/release_workflow.rs` refuses any other command, shell or key (MIS-0059). The checker is a line scan, so it refuses what it cannot read instead of parsing it (MIS-0063): ANSI-C quoting (`$'`), `printf -v`, `@P` expansion, `test -v` and `[ -v`, the numeric operators of `[` and `test` (`-eq -ne -lt -le -gt -ge`), any `set` but `set -euo pipefail`, and a `gh release create` whose arguments are not exactly those of the committed workflow (another repository, tag or file, an added option). It guards a review slip, not a hostile editor of the file. It downloads the artifact, checks that it holds exactly the two files and that the checksum line names the asset and matches it, then creates the release of the tag with the two files (`gh release create --verify-tag`, with the token of the run).
4. Check the release by hand once (below), then use the tag as the policy of new repositories, and `codebase update --to <layer>@vX.Y.Z` in existing ones.

Every action of the workflow, and the checkout of the generated `check.yml` (base 1.4.0), is pinned by its commit. `xtask/tests/release_workflow.rs` holds the workflow to these rules (triggers, permissions, the token, the pins, the asset), and `crates/codebase/tests/ci_install.rs` runs the script that writes the two files and then the install step on what it wrote.

## Checking a release by hand

```text
curl --proto '=https' --tlsv1.2 -fsSLO https://github.com/forgeron-sh/codebase/releases/download/vX.Y.Z/codebase-x86_64-unknown-linux-musl
curl --proto '=https' --tlsv1.2 -fsSLO https://github.com/forgeron-sh/codebase/releases/download/vX.Y.Z/codebase-x86_64-unknown-linux-musl.sha256
sha256sum --check --strict codebase-x86_64-unknown-linux-musl.sha256
chmod +x codebase-x86_64-unknown-linux-musl && ./codebase-x86_64-unknown-linux-musl --version
```

## The install step of the generated CI

The question `codebase_install` of the layer `base` (not asked, recorded in `.codebase/answers.toml`) names the step:

- `release` (the default): the step above. It refuses a version that is not a plain tag, downloads over https only (`--proto '=https' --tlsv1.2`), refuses a checksum file that is not one line (empty lines apart) in either spelling of `sha256sum`, `<hex>  <asset>` or `<hex> *<asset>` (`sha256sum -b`), that names the asset, refuses a binary whose SHA-256 differs, and only then installs it in `$RUNNER_TEMP` and adds it to `$GITHUB_PATH`. It never uses a token. When no layer is read from `gh:forgeron-sh/codebase…@<tag>` (a `path:` or `git:` policy), no version can be pinned: the step fails with an `::error::` that says what to answer. When the layers are read at a tag the step cannot download, the `::error::` names the tag and the rule (a letter or a digit, then letters, digits and `. _ + -`).
- `none`: no step; the runner already has `codebase` on its `PATH`.
- Any other answer, one line: the command of the step, as the organisation distributes `codebase` (a mirror, an internal package).

The version follows the tag of the layers: `codebase update --to base@vX.Y.Z` rewrites `extends` and the step pins the new tag.

## The Action

The composite action `forgeron-sh/codebase` (`action.yml`, MIS-0062) installs a release with the same checks as the step above, and restores and saves the task cache: see "The Action" in `docs/ci.md`. It exists at a tag only once a tag is pushed from a commit that holds `action.yml`, and its default `version` names a release that exists: after pushing a tag, bump the default of the input `version` by hand in a later commit. The generated `check.yml` of the layer `base` does not use it yet (a later mission: it needs the tag of a release that holds `action.yml`).

## What the checksum proves, and what it does not

The SHA-256 comes from the same release as the binary. It proves that the binary was not damaged or cut on its way, and that it is the file the release holds; it does not prove who built it. Anyone who can replace the assets of the release can replace both files. Provenance (a signature, a build attestation) is not part of this release yet (NB-0018 says the same of the tools `codebase` installs).

## Limits

- The binary prints `codebase 0.0.0` for `--version`: the version of the workspace (`Cargo.toml`) is not tied to the tag yet. The tag, not the printed version, says which release it is.
- Linux on x86-64 only. A runner of another system or architecture answers `codebase_install` with its own command.
