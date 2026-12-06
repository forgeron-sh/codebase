+++
id = "TSK-0110"
title = "MIS-0045 coder leftovers"
status = "triage"
priority = ""
source = "NB-0110 (archive/notebook/NB-0110-mis-0045-coder-leftovers.md)"
closed_by = ""
+++

Limits the MIS-0045 coder left on purpose, or found and did not fix (`work/runs/MIS-0045/report.md`).

- N1: the SHA-256 that the install step of `check.yml` checks comes from the same release as the binary. It proves integrity (the file is the one the release holds, not cut or damaged), not provenance: whoever can replace the assets of a release replaces both. A signature or a build attestation (NB-0018) is the next step; `docs/release.md` says so.
- N2: the released binary prints `codebase 0.0.0`: the version of the workspace (`Cargo.toml`, outside the mission's `touches`) is not tied to the tag. The tag says which release it is. A later mission can set the workspace version at release time, or check in `release.yml` that it equals the tag.
- N3: a `path:` source is recorded relative to the repository (J1). When there is no relative path (another drive on Windows, a path that is not UTF-8) the absolute path is kept. When the repository and the policy share only the filesystem root (a repository in `/tmp`, the policy in `/home/<name>/...`), the relative path climbs to the root and spells the absolute path (`../../../home/<name>/codebase/layers/base`): it is relative but no more portable. The CI run on 2df5b49 showed it (`replayable_source::a_path_policy_says_it_is_not_replayable_and_records_a_relative_source` with the scratch in `/tmp` and the checkout in `/home/runner`); the test now places the policy beside the repository as on the author's machine. The "not replayable" line is printed in every case.
- N4 (limit stated by MIS-0059: `codebase update` prints no line, `crates/codebase/src/update.rs` is outside its `touches`; the CHANGELOG of base 1.4.0 and `docs/update.md` say that the CI step fails until `codebase_install` is answered or the layers are read from a release tag): with the default answer `release`, a repository read from a `git:` or `path:` policy (the examples `shop` and `shop-rust`, the update tests) gets an install step that fails on purpose, with an `::error::` that says to read the layers from a release tag or to answer `codebase_install`. `codebase update` of such a repository to base 1.3.0 therefore turns its CI red until the owner answers. The CHANGELOG of base 1.3.0 and `docs/update.md` say it; a later version could make `codebase update` print a line about it.
- N5: the install step pins the tag of the first source of `extends` written `gh:forgeron-sh/codebase…@<tag>`. A repository whose layers are read at two different tags (`update --to base@v1.4.0` while `rust` stays at `@v1.3.0`) installs the tag of the first one, `base` in the shapes of the tree.
- N6: `release.yml` installs `musl-tools` from the Ubuntu archive of the runner (apt, not pinned to a version). The C compiler only builds the C and assembly of `ring`; a change there changes the binary, not the source it is built from.
- N7: the actionlint run of the coder (1.7.7, checksum checked against the release's own `checksums.txt`, so integrity only) used the shellcheck of the Ubuntu archive (0.9.0, apt). Neither is part of CI; `release.yml` and the generated `check.yml` are only line-checked there.
