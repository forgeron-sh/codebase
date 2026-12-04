# Running with the tools of the contract

`codebase exec` runs a command with the tools of the contract first on its PATH (`design/05` section 6, DEC-0020). Codebase builds that PATH: it is never only inherited. The tools are those `codebase setup` installed into the tool store (`docs/store.md`, `docs/cli.md`); `exec` installs and downloads nothing.

## `codebase exec [--strict] [--platform <id>] -- <command> [args...]`

It runs at the root of the repository, where `codebase.toml` is.

1. Each tool of `[toolchain.tools]` (a tool read `from` a native file, or installed by a `source` or a `manager`, is not one) is found in the store with `codebase_store::locate`, for the platform of the machine or the one `--platform` names. A tool that is not installed is an error naming it and saying to run `codebase setup` (CBK-0497). The marker of its tree must hold the SHA-256 of its entry in `codebase.lock` for that platform: a tree from another archive, or a tool the lock has no entry of, is an error (CBK-0507). Every tool is checked, each problem is said, and nothing runs.
2. The PATH of the command is the directory of each tool's binary (the directory of the manifest's `bin_path` in the tree), in the order `codebase.toml` writes `[toolchain.tools]` (the tools only a layer pins come after, by name), each directory once, then:
   - the inherited PATH, as it is written (its empty entries too);
   - with `--strict`, only the system directories of the list below.
3. The environment of the command is the inherited one, or with `--strict` only the variables of the allowlist below. Then `PATH` is the one built, and `GOTOOLCHAIN=local` is set when the contract has a `go` entry (`[toolchain] go`, or a tool named `go`: Go must not download another toolchain, `design/05` section 9). `RUSTUP_TOOLCHAIN` is not set: rustup reads `rust-toolchain.toml`. No other variable is added; without `--strict`, nothing inherited is removed.
4. The command is looked up in the directories of the PATH built (below), then run directly, with no shell, in the current directory, with the standard input, output and error of `codebase`.

### `--strict`

The system directories, after the tools:

| System | Directories |
| --- | --- |
| Unix (Linux, macOS) | `/usr/bin`, `/bin` |
| Windows | `%SystemRoot%\System32`, read from the `SystemRoot` variable of Codebase's own environment; none when it is not set |

The allowlist, the same on every system (on Windows, names are compared without case, and the Windows names below are kept too):

- `HOME`, `USERPROFILE`
- `TMPDIR`, `TEMP`
- `LANG`, `TERM`, `CI`
- the proxy variables: `HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`, `ALL_PROXY`, and the same names in lower case
- every variable whose name starts with `CODEBASE_`, but `CODEBASE_MATRIX_*`: Codebase sets those for the axes of a matrix (`docs/plan.md`), so one of its own environment reaches no command and no task

On Windows only, the command also keeps the few variables Windows itself needs to start a program (MIS-0030), compared without case like the allowlist. It is one list in the code (`codebase_rules::delegate::WINDOWS_SYSTEM_VARIABLES`), shared by `exec --strict`, the tasks of `codebase run` and the delegate rules (`codebase check`). A name is on it when a check on the Windows CI runner fails without it, when a primary source says a program reads it, or, for `WINDIR` and `PATHEXT`, so that the delegate rules keep what they passed before MIS-0030; no variable that holds a credential or a token is ever on it, and nothing is kept by a pattern but `CODEBASE_`.

| Name | Why |
| --- | --- |
| `SystemRoot` | Without it Node aborts at start-up ("Assertion failed: ncrypto::CSPRNG(nullptr, 0)", exit 134), and so do `npm` and `npx`, which run it: the system cannot load its cryptography provider. Shown on the Windows CI runner (windows-2025, Node 24.22.3): job 142008774371, where `node -e "require('crypto').randomUUID()"`, `npm --version` and `npx --version` exit 134 with the allowlist and `TEMP`, `TMP`, `WINDIR`, `PATHEXT`, and exit 0 once `SystemRoot` is added; before MIS-0030, job 141975092853 (`exec --strict -- node`, exit 134). |
| `WINDIR`, `PATHEXT` | Kept so that the delegate rules keep what they passed before MIS-0030 (owner decision, 2026-11-30). Not shown to be needed by Node or npm: they start without them (diagnostic job 142008774371). |
| `TEMP`, `TMP` | The directory of temporary files of a Windows program is the first of `TMP`, `TEMP`, `USERPROFILE` and the Windows directory that is set ([GetTempPath2W](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-gettemppath2w), [GetTempPathW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-gettemppathw), Microsoft): without them a program writes its temporary files elsewhere than the user asked, or in the Windows directory, where a user cannot. `TEMP` is already in the allowlist of every system; `TMP`, read first, keeps the directory the user chose. |

The names examined and left out, because nothing failed without them on the runner (job 142008774371) and no primary source says a program needs them: `ComSpec` (`cmd`, which runs the `.cmd` files of npm, defines it for the scripts it runs when it is absent: observed on the Windows CI runner since MIS-0026, and allowed for by `WINDOWS_SHELL_OWN` in `crates/codebase/tests/run_env.rs`), `APPDATA` and `LOCALAPPDATA` (without `LOCALAPPDATA`, npm keeps its cache in `%USERPROFILE%\npm-cache` instead of `%LOCALAPPDATA%\npm-cache`: it works, in another place), `PROCESSOR_ARCHITECTURE` and `NUMBER_OF_PROCESSORS`. Leaving `LOCALAPPDATA` out is a decision, not an oversight: the owner's delegated decision of 2026-12-01 (MIS-0036, NB-0047) keeps the smallest environment that works, so a user who runs npm both inside and outside Codebase on Windows has two caches.

On Unix (Linux, macOS) nothing changes: the environment of `--strict` is the allowlist above, and a Windows name set in Codebase's environment there (`SystemRoot`, `WINDIR`, `PATHEXT`, `TMP`) is not kept.

A variable of the allowlist that is not set in Codebase's environment is not set for the command. A name that is not valid Unicode is never kept.

The tasks of `codebase run` start from this allowlist and these system directories, with the same code (`docs/run.md`).

### How the command is found

- A command that holds a path separator (`/`, and also `\` on Windows) is a path: it is run as it is, relative to the current directory, and not looked up.
- Otherwise each directory of the PATH built is tried in order: the tools' directories first, then the inherited PATH as it is written, so a `.` or relative entry there is searched relative to the current directory. Only an empty entry is skipped.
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

The identity names the toolchain that is actually on the PATH `exec` builds: the input the task key holds as its `toolchain` component (`docs/cache.md`, `design/05` section 6). `codebase exec --print-identity [--platform <id>]` prints it and runs nothing (a command given after `--` is not run). It is made by `codebase_store::identity`, a pure read: the markers of the store and the bytes of the native files, which the command reads. Nothing is executed, no tool is asked its version.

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
- One `from` line per toolchain entry read `from` a native file (`[toolchain] rust = { from = "rust-toolchain.toml" }`, or a tool of `[toolchain.tools]` with `from`): the entry, the `from` value, the pin the file holds and the SHA-256 of the file's bytes, with every CRLF made LF first (a checkout with `core.autocrlf=true` gives the identity of the same commit elsewhere). The file must be valid UTF-8. The pin is the `channel` of `rust-toolchain.toml`, the `toolchain` directive of `go.mod` or else its `go` directive (words separated by spaces or tabs, a trailing `// comment` ignored, without the `go` prefix of a toolchain name), the locked `version` of `Cargo.lock:<package>`, the version of `.nvmrc`, `.node-version`, `.python-version` or `.bun-version`. A file that cannot be read, that is not a relative path inside the repository, that is not valid UTF-8, or that holds no pin of one word, is an error (CBK-0508).
- The `tool` lines are sorted, then the `from` lines; each line ends with LF; no absolute path and no time is written. The same repository and store give the same bytes on every system.
- The last line, `identity sha256:<hex>`, is the SHA-256 of the text above it, and its hash.

A tool pinned in `[toolchain]` with a version only (`node = "22.12.0"`) is not installed by Codebase yet and is not in the identity.

## `codebase doctor`

Says what in the machine would make an install or an exec fail or differ from the lock (`design/05` section 9). It runs at the root of the repository, runs no process, and changes nothing: the one write is the check of the home of the store below, which writes a small file, puts it on disk and removes it. Every variable it reads is read once, at the start, and the checks are given the environment as a value.

One finding per line, `ok`, `info`, `warning` or `error`, in this order:

```text
ok: home: the tool store's home exists and is writable
ok: tool acme: 1.0.0 is installed for linux-x64-gnu, from the archive of the lock
warning[CBK-0497]: tool acme-b: 2.0.0 is not installed for linux-x64-gnu; fix: run `codebase setup`
ok: lock: codebase.lock has every tool of the contract for linux-x64-gnu
ok: rust: cargo on PATH is a rustup proxy: `/home/me/.cargo/bin/cargo`
ok: go: GOTOOLCHAIN is not set; `codebase exec` sets it to local
warning[CBK-0514]: go: GOSUMDB=off: Go toolchain downloads fail with it, and GOPRIVATE does not apply to toolchains; fix: ...
ok: go: GOFLAGS is not set
info: network: HTTPS_PROXY is set (host proxy.example)
ok: network: NO_PROXY is not set
ok: network: CODEBASE_OFFLINE is not set
```

`ok` and `info` lines are `<severity>: <subject>: <text>`; a warning or an error is `<severity>[<code>]: <subject>: <text>; fix: <fix>`.

| Subject | When | What is checked |
| --- | --- | --- |
| `home` | always | The home of the store (`CODEBASE_HOME`, `docs/store.md`) exists and is a directory, or does not exist yet and the nearest directory above it exists and has a write permission (`ok`: `codebase setup` creates it). An existing home has a write permission (Unix: a write bit; the read-only attribute of a directory is not read on Windows, where it does not stop writes), and takes a file: a small file is created, written, put on disk and removed; a file system with no free space fails there. Each failure is an error (CBK-0512), as is a home that cannot be found (CBK-0493). The path of the home is never printed. |
| `tool <name>` | each tool of `[toolchain.tools]`, in the order of `codebase.toml` | Installed for the platform of the machine (a warning, CBK-0497, when not); the marker of its tree holds the SHA-256 of the lock entry (an error, CBK-0507, when not); the binary of the manifest's `bin_path` is there (an error, CBK-0497, when not). Installed with no lock entry to check it against is `info`. A manifest of `tools/` that cannot be read is an error with its own code. |
| `lock` | when there are tools | `codebase.lock` has an entry of every tool at the contract's version for the platform of the machine (`frozen` of MIS-0019): one error per tool or platform missing (CBK-0455). |
| `tools` | no tool | `ok`: nothing to check. |
| `platform` | a machine that is not one of the platforms | An error (CBK-0504); the tools and the lock are not checked. |
| `rust` | the contract has a `rust` entry (`[toolchain] rust`, or a tool named `rust`) | The `cargo` found first on PATH (`cargo` on Unix, `cargo.exe` on Windows, a file with an execute bit on Unix) is in a directory where rustup puts its proxies: `$CARGO_HOME/bin`, the `.cargo/bin` sibling of `$RUSTUP_HOME`, or `.cargo/bin` in the user's home (`HOME`, `USERPROFILE` on Windows); compared as written, then with links resolved. Another one (Homebrew's, a distribution's) is an error (CBK-0513): it ignores `rust-toolchain.toml`. No `cargo` on PATH, or none of the variables set, is a warning. `cargo` is not run, so the toolchain rustup would choose is not said. |
| `go` | the contract has a `go` entry | `GOTOOLCHAIN`, `GOSUMDB` and `GOFLAGS` as seen: `ok` when not set (or `GOTOOLCHAIN=local`), `info` otherwise. `GOTOOLCHAIN` and `GOSUMDB` show their value, split into words on spaces and commas, every word that holds an `@` or `://` replaced as a whole by `<redacted>`. `GOFLAGS` shows only the names of its flags (`-ldflags`, never its value); a word that is not a flag is `<redacted>`. `GOSUMDB=off` is a warning (CBK-0514) that explains it: Go toolchain downloads fail with it, and `GOPRIVATE` does not apply to toolchains; in an air-gapped company Go toolchains come through `GOPROXY`. Codebase does not work around it. |
| `bun` | the contract has a `bun` entry, on an x86-64 machine | The CPU has SSE4.2, which Bun needs, read from the CPU's feature flags (`is_x86_feature_detected!`), not from a process: a warning when it has not (CBK-0515). On other machines, no line. |
| `network` | always | `HTTPS_PROXY` (or `https_proxy`), `NO_PROXY` (or `no_proxy`) and `CODEBASE_OFFLINE`: `ok` when not set, `info` when set. No value is shown: only the host of the proxy URL, read after the last `@` of the whole value (whatever the password holds), without its port or path. A proxy whose host cannot be read is a warning that says only `set (not readable)` (CBK-0516). |

Exit codes, those of `codebase check`: 0 no error (warnings and `info` included), 1 an error, 2 `codebase.toml` or `codebase.lock` is invalid or cannot be read.

Not checked here: the network itself (`doctor --network`), certificate bundles, the version of `git` or of Codebase.

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are `CBK-0507` to `CBK-0516`, in `codebase_store::exec_codes`, after those of the store (`docs/store.md`).

- CBK-0507: the tree installed for a tool is not the archive of its lock entry (its marker holds another SHA-256), or the lock has no entry of the tool at the contract's version for the platform. Run `codebase setup`.
- CBK-0508: a file a toolchain entry is read `from` cannot be read, is not a relative path inside the repository, or is not valid UTF-8, or holds no pin that the identity can read (one word, no space). Write the pin in the file, or change `from`.
- CBK-0509: the command is not on the PATH `codebase exec` built; the error names that PATH. Add the tool to `[toolchain.tools]` and run `codebase setup`, or install the command on the machine.
- CBK-0510: the command was found and could not be started (not a program of this system, no permission), or a directory of the PATH holds the separator of PATH (`:` on Unix, `;` on Windows) and the PATH cannot be built.
- CBK-0511: the command was stopped by a signal, and has no exit code.
- CBK-0512: (`doctor`) the home of the tool store cannot be used: it is not a directory, it has no write permission or does not take a file, its file system has no free space, or it does not exist and the directory it would be made in is not writable. Set `CODEBASE_HOME` to a writable directory, or fix the permission or the space.
- CBK-0513: (`doctor`) the `cargo` found on PATH is not in a directory of rustup's proxies, or no `cargo` is on PATH, or the directories of rustup cannot be found from the environment. Put rustup's directory first on PATH, or install Rust with rustup.
- CBK-0514: (`doctor`) `GOSUMDB=off`: Go toolchain downloads fail, and `GOPRIVATE` does not apply to toolchains. Let Go toolchains come through `GOPROXY` and leave `GOSUMDB` on.
- CBK-0515: (`doctor`) the CPU has no SSE4.2, which Bun needs on x86-64. Run Bun on another machine.
- CBK-0516: (`doctor`) `HTTPS_PROXY` is set to a value whose host cannot be read. Write it as `http://host:port`.
