+++
id = "TSK-0111"
title = "MIS-0045 review leftovers"
status = "triage"
priority = ""
source = "NB-0111 (archive/notebook/NB-0111-mis-0045-review-leftovers.md)"
closed_by = ""
+++

Non-blocking findings of the two MIS-0045 reviews (`work/runs/MIS-0045/review.md`, `review-2.md`).

- N1 (fixed by MIS-0059 J1: allowlist of commands, `shell: bash`, fixed environment): `xtask/tests/release_workflow.rs:326-347` checks the `publish` job's scripts with a denylist and never reads `shell:`; edits that make `publish` run repository code still pass (`"dist/$ASSET" --version`, `/usr/bin/git clone … && /bin/bash …`, `perl`, `ruby`, `pwsh`, `awk`, `find -exec`, `. file`, a `shell: python {0}` step). `docs/release.md` ("runs no code of the repository") rests on human review. An allowlist of the commands `publish` may run would close it.
- N2: `release_workflow.rs:9` has a doc line over 100 columns.
- N3: a repository in `/tmp` with its policy under `/home` records `path:../../../../home/<user>/...`: relative, so acceptance 3 holds to the letter, but it spells the home path (NB-0110 N3).
- N4 (fixed by MIS-0059 J2: both spellings accepted, one line only): the install step's `\*?` cannot match `sha256sum -b` output (one space before `*`); it fails closed. Only the first line of the checksum file is read.
- N5: with a `path:` policy changed in place, a new question makes `update` fail with CBK-0403 (DEC-0050, older behaviour), so NB-0110 N4's "CI red after update" is reached only through `git:` sources.
- N6 (fixed by MIS-0059 J2: the step names the tag and the rule): a tag with characters outside the allowed set gets a misleading "no layer is read from gh:…" message from the install step.
- N7 (fixed by MIS-0059 J3: pinned by commit, base 1.4.0): the generated `check.yml` still pins `actions/checkout` by tag (`v4.2.2`), not by commit (older than this mission).
