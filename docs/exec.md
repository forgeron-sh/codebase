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
| 1 | the command was stopped by a signal (CBK-0511, with the signal's number on Unix), or a manifest of `tools/` is invalid |
| 2 | `codebase.toml` or `codebase.lock` is invalid or cannot be read |
| 4 | a tool is not installed or its tree is not the lock's, the command cannot be found or started, the home of the store cannot be found, this machine is not one of the platforms |

The codes of `exec` overlap the command's own: a script that must tell them apart reads the `error[CBK-...]` line on standard error.

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are in `codebase_store::exec_codes`.

- CBK-0507: the tree installed for a tool is not the archive of its lock entry (its marker holds another SHA-256), or the lock has no entry of the tool at the contract's version for the platform. Run `codebase setup`.
- CBK-0509: the command is not on the PATH `codebase exec` built; the error names that PATH. Add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine.
- CBK-0510: the command was found and could not be started (not a program of this system, no permission), or a directory of the PATH holds the separator of PATH (`:` on Unix, `;` on Windows) and the PATH cannot be built.
- CBK-0511: the command was stopped by a signal, and has no exit code.
