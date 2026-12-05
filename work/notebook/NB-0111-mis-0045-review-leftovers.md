# NB-0111: MIS-0045 review leftovers

status = "open"

Non-blocking findings of the two MIS-0045 reviews (`work/runs/MIS-0045/review.md`, `review-2.md`).

- N1: `xtask/tests/release_workflow.rs:326-347` checks the `publish` job's scripts with a denylist and never reads `shell:`; edits that make `publish` run repository code still pass (`"dist/$ASSET" --version`, `/usr/bin/git clone … && /bin/bash …`, `perl`, `ruby`, `pwsh`, `awk`, `find -exec`, `. file`, a `shell: python {0}` step). `docs/release.md` ("runs no code of the repository") rests on human review. An allowlist of the commands `publish` may run would close it.
- N2: `release_workflow.rs:9` has a doc line over 100 columns.
- N3: a repository in `/tmp` with its policy under `/home` records `path:../../../../home/<user>/...`: relative, so acceptance 3 holds to the letter, but it spells the home path (NB-0110 N3).
- N4: the install step's `\*?` cannot match `sha256sum -b` output (one space before `*`); it fails closed. Only the first line of the checksum file is read.
- N5: with a `path:` policy changed in place, a new question makes `update` fail with CBK-0403 (DEC-0050, older behaviour), so NB-0110 N4's "CI red after update" is reached only through `git:` sources.
- N6: a tag with characters outside the allowed set gets a misleading "no layer is read from gh:…" message from the install step.
- N7: the generated `check.yml` still pins `actions/checkout` by tag (`v4.2.2`), not by commit (older than this mission).
