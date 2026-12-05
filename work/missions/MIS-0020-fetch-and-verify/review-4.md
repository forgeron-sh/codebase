# MIS-0020 review, round 4 (full lane, head 5ecddb9)

Written by the orchestrator from the reviewer's message (the session cannot write files).

Verdict: valid, no blocking finding by the letter. J1 to J5 hold. B4, N2, N3 and pax `g` records fixed and reproduced; every figure of `docs/fetch.md` reproduced within a few percent. fmt, clippy, nextest (783 passed, 9 skipped), deny, lint-selftest and `xtask shop --check` clean on Linux.

Findings, all closed in round 5 (57f5ba5) except where noted:

- N1: a 10 MB tar.gz of 67 000 units (a pax `x` header of 65 535 bytes with 13 107 records `5 a=\n`, then an empty file) took 94.9 s of CPU within the default limits (83.8 s with 6-byte records). Closed: 64 records per pax header, pax bytes counted.
- N2: links could leave the destination on macOS through NFC/NFD equivalence (`d/<e acute NFC>` to `..`, `d/x` to `<NFD>/..`); not reproduced (no macOS); trailing dot or space on Windows probably the same class. Closed by refusing non-ASCII link names and targets and trailing dots or spaces, on every platform.
- N3: any zip with a second end-record signature in its last 64 KiB was refused, including a stored nested zip (reproduced with Info-ZIP `zip -r -y`). Closed.

Process: tests before code; two time bounds loosened after their commit (24c91f8); scope inside `touches`; no new dependency. Three new tests passed on the old code and prove nothing about the fix (NB-0024).

Normal archives from GNU tar 1.35 (all formats), Python 3.13, Info-ZIP 3.0, Go 1.24 and Rust (`zip`, `tar`) extract; the only refusal was N3.

Not run: macOS, Windows, bsdtar, a 4 GiB real extraction.
