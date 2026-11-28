+++
id = "MIS-0023"
title = "`codebase exec` with a PATH built by Codebase, the toolchain identity, and `doctor`"
initiative = "INI-0003"
status = "ready"
depends_on = ["MIS-0022"]
decided = ["DEC-0018", "DEC-0019", "DEC-0020", "DEC-0039"]
touches = ["crates/codebase/", "crates/codebase-store/", "crates/codebase-tools/", "Cargo.toml", "Cargo.lock", "tests/fixtures/exec/", "tests/expect/exec/", "docs/exec.md", "docs/store.md", "docs/cli.md"]
risk = "T1"
needs_owner = []
+++

## Objective

A command runs with the tools of the contract on its PATH, and the toolchain that is actually on that PATH can be named exactly (the input the task engine will put in cache keys). `codebase doctor` says what in the machine would make an install or an exec fail or differ from the lock. This closes the toolchain half of INI-0003.

## Why

`design/05` §6 and DEC-0020: `codebase exec` is the primary activation, PATH is built by Codebase and never only inherited, and the toolchain identity in a cache key is the toolchain actually on PATH. `design/05` §9 lists what `doctor` checks. The engine half of the initiative is cut after this mission and depends on how the environment is built here.

## Constraints

- `codebase exec [--strict] [--platform <id>] -- <command> [args...]`, in `crates/codebase`:
  - Resolves each tool of `[toolchain.tools]` with `codebase_store::locate` for the current platform. A tool that is not installed is an error naming the tool and saying to run `codebase setup`; nothing is downloaded.
  - PATH of the child: the `bin` directories of the tools in the order of the contract, then the inherited PATH. With `--strict`, then only the system directories of a fixed list per platform (the list is data in the code and in `docs/exec.md`; Unix: `/usr/bin`, `/bin`; Windows: the `System32` directory read from the `SystemRoot` variable), and the environment of the child is reduced to a fixed allowlist (`HOME` or `USERPROFILE`, `TMPDIR` or `TEMP`, `LANG`, `TERM`, `CI`, proxy variables, `CODEBASE_*`), the same list in `docs/exec.md`.
  - The child's exit code is the command's exit code; a signal is reported in the way the existing commands report it; a command not found is its own error naming the PATH it searched.
  - `GOTOOLCHAIN=local` is set for the child when the contract has a `go` entry (`design/05` §9); `RUSTUP_TOOLCHAIN` is not set (rustup reads `rust-toolchain.toml`). No other variable is added.
- Identity: `identity(contract, home, platform) -> Identity`, a pure read in `codebase-store` or `codebase-tools`: for each tool of the contract installed in the store, `name`, `version`, `platform` and the sha256 of its archive (from the install marker of MIS-0021, checked against the lock entry); for an entry with `from`, the file read and its relevant value (the `channel` of `rust-toolchain.toml`, the `toolchain` or `go` line of `go.mod`) with the sha256 of the file's bytes; nothing is executed. Output is a stable, sorted, byte-for-byte reproducible text (`tests/expect/exec/identity-*.txt`) and a stable hash of it. `codebase exec --print-identity` prints it without running anything.
- `codebase doctor`, read-only, one finding per line with a severity (`ok`, `info`, `warning`, `error`) and the exit code of the existing `check` convention:
  - `$CODEBASE_HOME` exists or can be created, is writable, and its free space is not zero;
  - for each tool of the contract: installed or not for the current platform, the marker's hash equals the lock entry's, the `bin_path` files exist;
  - the lock covers the current platform for every tool (`frozen` of MIS-0019);
  - `cargo` resolves to a rustup proxy when the contract has a `rust` entry: the path found on PATH is under the rustup home (`RUSTUP_HOME` or `~/.rustup`'s sibling `.cargo/bin`), not another location such as a Homebrew prefix (`design/05` §9); no process is run for this check;
  - a `go` entry: `GOTOOLCHAIN`, `GOSUMDB` and `GOFLAGS` as seen, with the explanation of `design/05` §9 when `GOSUMDB=off` (toolchain downloads fail) and nothing worked around;
  - a `bun` tool on an x86-64 machine: whether the CPU has SSE4.2 (`design/05` §9; read from the CPU feature flags through `std`, not a process); on other architectures, nothing is said;
  - the network settings as seen: `HTTPS_PROXY`, `NO_PROXY`, `CODEBASE_OFFLINE`, with values shown only as present or absent and the host part of a proxy URL without userinfo.
- No secret in any output or fixture. No new third-party dependency. Rust rules of `AGENTS.md`; `std::process::Command` is used only in the binary's `exec` to run the user's command and in tests.
- Error codes from the first free `CBK-` number after MIS-0022's (grep the crates and `docs/*.md` at launch), each described once in `docs/exec.md`.

## Spikes

None.

## Out of scope

`doctor --network` (testing each host), custom CA bundles, shims and the shell hook (`codebase activate`), `codebase run`, the task graph and the cache key (engine half), delegated toolchains' installation (rustup, uv, Go download themselves), `uv` identity, Java, Windows `.cmd` shims. Setting `JAVA_HOME`.

## Context

`design/05` §6, §9, §10; DEC-0020; MIS-0021 and MIS-0022 and their docs; `docs/tools.md`, `docs/store.md`, `crates/codebase/src/main.rs`; DEC-0039.

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | `exec` runs with the PATH built by Codebase | `cargo nextest run -p codebase --test exec`: with two fixture tools installed in a temporary home (a small script or binary that prints its own name and `PATH`), `exec -- acme` finds the tool first on PATH; `--strict` shows the reduced PATH and environment of `docs/exec.md` and nothing inherited beyond the allowlist; the exit code and the not-installed and not-found errors are as stated; `GOTOOLCHAIN=local` appears with a `go` entry and not without |
| J2 | the identity is exact and stable | `cargo nextest run -p codebase --test identity`: the identity of a fixture repository equals `tests/expect/exec/identity-*.txt` byte for byte on the three systems; changing one byte of a tool's archive marker, the version or `rust-toolchain.toml` changes the hash, and changing nothing does not; `exec --print-identity` runs no process (the test's tool script leaves a file if it runs) |
| J3 | `doctor` names what is wrong | `cargo nextest run -p codebase --test doctor`: one test per check above with the exact output (`tests/expect/exec/doctor-*.txt`), including a tool whose marker differs from the lock, a cargo found outside the rustup home, `GOSUMDB=off`, an unwritable home (skipped where the platform cannot make one), and a clean repository that gives only `ok` lines; the full `cargo nextest run --workspace --locked`, clippy, `cargo deny check` and `cargo xtask shop --check` are clean |

## Stop when

Building a strict environment needs a variable that is not in the allowlist for a fixture tool to run on one of the three systems: record which and ask. A check of `doctor` needs a process to be run. The identity needs a field that MIS-0021's marker does not hold.

## Log
