# Running with the tools of the contract

`codebase exec` runs a command with the tools of the contract first on its PATH (`design/05` section 6, DEC-0020). Codebase builds that PATH: it is never only inherited. The tools are those `codebase setup` installed into the tool store (`docs/store.md`, `docs/cli.md`); `exec` installs and downloads nothing.

## `codebase exec [--strict] [--platform <id>] -- <command> [args...]`

It runs at the root of the repository, where `codebase.toml` is.

1. Each tool of `[toolchain.tools]` (a tool read `from` a native file, or installed by a `source` or a `manager`, is not one) is found in the store with `codebase_store::locate`, for the platform of the machine or the one `--platform` names. A tool that is not installed is an error naming it and saying to run `codebase setup` (CBK-0497). The marker of its tree must hold the SHA-256 of its entry in `codebase.lock` for that platform: a tree from another archive, or a tool the lock has no entry of, is an error (CBK-0507). Every tool is checked, each problem is said, and nothing runs.
2. The PATH of the command is the directory of each tool's binary (the directory of the manifest's `bin_path` in the tree), in the order `codebase.toml` writes `[toolchain.tools]` (the tools only a layer pins come after, by name), each directory once, then:
   - the inherited PATH, as it is;
   - with `--strict`, only the system directories of the list below.
3. The environment of the command is the inherited one, or with `--strict` only the variables of the allowlist below. Then `PATH` is the one built, and `GOTOOLCHAIN=local` is set when the contract has a `go` entry (`[toolchain] go`, or a tool named `go`: Go must not download another toolchain, `design/05` section 9). `RUSTUP_TOOLCHAIN` is not set: rustup reads `rust-toolchain.toml`. No other variable is added; without `--strict`, nothing inherited is removed.
4. The command is looked up in the directories of the PATH built (below), then run directly, with no shell, in the current directory, with the standard input, output and error of `codebase`.

### `--strict`

The system directories, after the tools:

| System | Directories |
| --- | --- |
| Unix (Linux, macOS) | `/usr/bin`, `/bin` |
| Windows | `%SystemRoot%\System32`, read from the `SystemRoot` variable of Codebase's own environment; none when it is not set |

The allowlist, the same on every system (on Windows, names are compared without case):

- `HOME`, `USERPROFILE`
- `TMPDIR`, `TEMP`
- `LANG`, `TERM`, `CI`
- the proxy variables: `HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`, `ALL_PROXY`, and the same names in lower case
- every variable whose name starts with `CODEBASE_`

A variable of the allowlist that is not set in Codebase's environment is not set for the command. A name that is not valid Unicode is never kept.

### How the command is found

- A command that holds a path separator (`/`, and also `\` on Windows) is a path: it is run as it is, relative to the current directory, and not looked up.
- Otherwise each directory of the PATH built is tried in order.
  - Unix: the file `<dir>/<command>`, when it is a regular file with an execute permission bit.
  - Windows: the extensions of `PATHEXT` (from Codebase's own environment; `.COM;.EXE;.BAT;.CMD` when it is not set) are tried in their order, as `<dir>/<command><ext>`; the bare name is tried first only when it already ends with one of them. A regular file matches.
- A command found nowhere is an error that names the PATH searched (CBK-0509). A file found that the system refuses to start is CBK-0510.

### Exit codes

| Exit | Meaning |
| --- | --- |
| the command's | the command ran: its own exit code, whatever it is |
| 1 | the command was stopped by a signal (CBK-0511, with the signal's number on Unix), a manifest of `tools/` is invalid, or (`--print-identity`) a native file has no pin |
| 2 | `codebase.toml` or `codebase.lock` is invalid or cannot be read |
| 4 | a tool is not installed or its tree is not the lock's, the command cannot be found or started, the home of the store cannot be found, this machine is not one of the platforms |

The codes of `exec` overlap the command's own: a script that must tell them apart reads the `error[CBK-...]` line on standard error.

## The toolchain identity

The identity names the toolchain that is actually on the PATH `exec` builds: the input the task engine will put in cache keys (`design/05` section 6). `codebase exec --print-identity [--platform <id>]` prints it and runs nothing (a command given after `--` is not run). It is made by `codebase_store::identity`, a pure read: the markers of the store and the bytes of the native files, which the command reads. Nothing is executed, no tool is asked its version.

```text
codebase-identity/1
platform linux-x64-gnu
tool acme 1.0.0 linux-x64-gnu sha256:<SHA-256 of its archive>
from go go.mod toolchain=1.23.4 sha256:<SHA-256 of go.mod>
from rust rust-toolchain.toml channel=1.93.0 sha256:<SHA-256 of rust-toolchain.toml>
identity sha256:<SHA-256 of the lines above>
```

- The first line is the format, `codebase-identity/1`; the second, the platform.
- One `tool` line per tool of `[toolchain.tools]`: its name, exact version, platform and the SHA-256 of the archive its tree was extracted from, read from the tree's marker (`.codebase-installed`, `docs/store.md`) and checked against the lock entry of the platform. A tool that is not installed (CBK-0497), a marker that is not the lock's, or a tool the lock has no entry of (CBK-0507) is an error: the identity is never made of a part of the toolchain.
- One `from` line per toolchain entry read `from` a native file (`[toolchain] rust = { from = "rust-toolchain.toml" }`, or a tool of `[toolchain.tools]` with `from`): the entry, the `from` value, the pin the file holds and the SHA-256 of the file's bytes. The pin is the `channel` of `rust-toolchain.toml`, the `toolchain` line of `go.mod` or else its `go` line (without the `go` prefix of a toolchain name), the locked `version` of `Cargo.lock:<package>`, the version of `.nvmrc`, `.node-version`, `.python-version` or `.bun-version`. A file that cannot be read, that is not a relative path inside the repository, or that holds no pin of one word, is an error (CBK-0508).
- The `tool` lines are sorted, then the `from` lines; each line ends with LF; no absolute path and no time is written. The same repository and store give the same bytes on every system.
- The last line, `identity sha256:<hex>`, is the SHA-256 of the text above it, and its hash.

A tool pinned in `[toolchain]` with a version only (`node = "22.12.0"`) is not installed by Codebase yet and is not in the identity.

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are in `codebase_store::exec_codes`.

- CBK-0507: the tree installed for a tool is not the archive of its lock entry (its marker holds another SHA-256), or the lock has no entry of the tool at the contract's version for the platform. Run `codebase setup`.
- CBK-0508: a file a toolchain entry is read `from` cannot be read, is not a relative path inside the repository, or holds no pin that the identity can read (one word, no space). Write the pin in the file, or change `from`.
- CBK-0509: the command is not on the PATH `codebase exec` built; the error names that PATH. Add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine.
- CBK-0510: the command was found and could not be started (not a program of this system, no permission), or a directory of the PATH holds the separator of PATH (`:` on Unix, `;` on Windows) and the PATH cannot be built.
- CBK-0511: the command was stopped by a signal, and has no exit code.
