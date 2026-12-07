+++
id = ""
title = "What MIS-0101 left open: engines of format on Windows and non-Linux-x64, no checksum, flaky interrupt test"
type = "TSK"
status = "triage"
priority = ""
source = "MIS-0101"
closed_by = ""
+++

## What

- The command of both engines of `format` runs through `sh`: oxfmt and Prettier do not work on Windows. A Windows form of the command needs the engine file to carry a second command, which the engine format does not have.
- The oxfmt and Prettier manifests install without a published checksum (trust on first use): neither vendor publishes one that a manifest could pin. Reconsider when they do.
- Only Linux x64 (glibc) ran from the real archives. The macOS, musl and arm64 archives of oxfmt are described by the manifest and not executed.
- The real-tool tests (`oxfmt_real`, `prettier_real`) did not run on the coder's machine (NB-0050: the session's proxy re-signs the TLS of github.com and Codebase trusts the built-in Web PKI roots only). They run in CI, job `oxfmt-prettier` of `tools-real.yml`.
- `codebase::run_checks_github an_interrupt_during_the_posting_stops_it` failed in two of five runs on this branch (exit 0, the test expects 1), alone and in the whole workspace. MIS-0101 touches nothing of the posting or of signals, so it looks like a timing assumption. Not compared with `origin/main`.

## Where

`layers/ts/engines/oxfmt.toml`, `layers/ts/engines/prettier.toml`, `registry/tools/oxfmt.toml`, `registry/tools/prettier.toml`, `crates/codebase/tests/run_checks_github.rs` (line 760).

## Triage

To be sorted by `nf-plan`.
