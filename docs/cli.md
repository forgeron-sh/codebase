# The commands of the tools

`codebase tool add`, `codebase tool outdated` and `codebase setup` (alias `codebase install`) put the pieces of `docs/tools.md` (manifests and the lock), `docs/fetch.md` (download and verify) and `docs/store.md` (the store) together: a repository pins a tool, and a clone installs exactly it (`design/05` sections 4, 5 and 8). They run at the root of the repository, where `codebase.toml` is, and read the manifest of a tool from `tools/<name>.toml`.

Each error has a code, what, why, fix and a docs link (DEC-0039); the codes are those of `docs/tools.md`, `docs/fetch.md` and `docs/store.md`. The exit codes are those of `codebase check`:

| Exit | Meaning |
| --- | --- |
| 0 | done, or nothing to do |
| 1 | refused, or a download, a checksum or a verification failed |
| 2 | `codebase.toml` or `codebase.lock` is invalid or cannot be read |
| 4 | the environment: the network (an answer with an error status included), the tool store, the platform of the machine |

A workflow problem of the merged contract (CBK-0539: a workflow of a layer named like a task of the repository, or the reverse; a step that names a workflow) is a contract error for every command that loads the contract: `codebase check`, `codebase commit-msg`, `codebase plan`, `codebase run`, `codebase tool add`, `codebase tool outdated`, `codebase setup` (and `codebase install`), `codebase exec` and `codebase doctor` print the same diagnostic (the text and line of the workflow or step, with its layer) and exit 2, before anything is downloaded, run or written. They check it at the one place they all reach after the merge of `extends` (MIS-0035, MIS-0036). `codebase check --contract` reads `codebase.toml` alone and does not merge the layers. It therefore skips, for a text that has `extends`, the workflow problems that need the whole workflow (CBK-0568, CBK-0570, a workflow with no steps, the names and targets of CBK-0539), and keeps those that depend on the text alone (CBK-0566, CBK-0567, CBK-0569, CBK-0571, CBK-0572, CBK-0573 to CBK-0578). CBK-0579 (a name of `env` in a `when` that `[env]` does not declare) is skipped for such a text as well: a layer may declare the name, so it is found in the merged contract.

A text a server sent (a tag, an error) is shown with its control characters escaped as `\u{..}`: it never reaches the terminal as an escape sequence or a line of its own.

`tool outdated` adds 10, as `codebase check-update` does.

## `codebase tool add <name>@<version>`

Pins the exact version in `[toolchain.tools]` of `codebase.toml` and writes the `[[tool]]` entry of `codebase.lock` for every platform of `[toolchain] platforms` (default: the five of `docs/tools.md`) that the manifest lists.

- The version is exact (the test of the lock: a digit first, no range, no wildcard, no alias; and no empty part between dots, so `1.2.0.` and `1..2` are refused), or `latest`. Any other alias or range (`lts`, `^1.2`) is refused before any network access (CBK-0500).
- `latest` of a `github-releases` source is the release that `<api>/repos/<owner>/<name>/releases/latest` names, read for `tag_name`, `prerelease` and `draft` only; a draft or a prerelease is refused (CBK-0502), and the version is what the manifest's `tag` (`v{version}`) leaves of the tag. A version whose build metadata is not semantic versioning's (`v2.0.0+a+b`, the rule of `docs/tools.md`) is refused as a prerelease is (CBK-0502, naming the tag; MIS-0038); `v1.0.0+build.7` is `1.0.0+build.7`. The base URL `<api>` is `--github-api`, else `CODEBASE_GITHUB_API`, else `https://api.github.com`. The request is anonymous: no token is read or sent, and a rate limit (`403`, `429`) is an error that says so (CBK-0503).
- `latest` of a `json-index` source is the newest version of the index by the rule of `docs/tools.md` (the highest `X.Y.Z` without a pre-release part, its `v` removed): `https://nodejs.org/dist/index.json`, which lists its alphas first, gives its newest release. The output says which entry it was and how many entries had no string version. An index with no such version is CBK-0502, one that is not an array of objects CBK-0501, one over 8 MiB CBK-0463; each names the index, and nothing is written.
- `latest` of a `git-tags` source is the newest version among the tags of the repository by the same rule: the names `git ls-remote --tags --refs <url>` lists (the `git` of the PATH, as for the layers, DEC-0046; the peeled `^{}` lines of annotated tags are not names), each taken whole, its `v` removed, or read through the `tag` template of `[versions]` when the manifest has one (`tag = "bun-v{version}"`: `bun-v1.2.0` is `1.2.0`, and a tag the template does not make is not a version; MIS-0032; no `v` is removed after the template, so `bun-vv9.9.9` is not a version; MIS-0034). Only an `https://` URL is listed. Tags with no such version are CBK-0502 naming the repository; a repository that cannot be reached, or no `git`, CBK-0460 (exit 4); offline, CBK-0457 before `git` is run. `git` is given a low-speed limit (`-c http.lowSpeedLimit=1 -c http.lowSpeedTime=60`, `docs/tools.md`): a server that sends less than one byte per second for 60 seconds ends the listing with CBK-0460 (MIS-0034).
- For each platform the manifest lists, the artifact is downloaded, hashed and, when the manifest has `[verify].checksums`, checked against the checksum file (`create_entry`, `docs/fetch.md`), in a temporary name of `tools/.downloads/` of the store that is removed at the end. The platforms the manifest does not list are named in the output, and get no entry (a musl platform, for example, `design/05` section 9). A manifest that lists none of the contract's platforms is refused (CBK-0473).
- An artifact that `codebase setup` cannot extract is never locked: when the artifact of a platform being locked is of a kind outside the list `codebase_fetch::EXTRACTABLE` (`tar.gz`, `zip`, `none`; today a `tar.xz`, NB-0022), the command is refused before any download, with one error per such platform naming it, the archive kind and the fix (another archive the vendor publishes for it, or the platform left out of `[toolchain] platforms`), CBK-0490, exit 1, and both files as they were. This holds also for a tool already pinned and locked at that version: `tool add` of it used to exit 0 ("already pinned and locked; nothing written") and exits 1 with CBK-0490 since MIS-0029, the lock unchanged. `codebase setup` makes the same check (below).
- Nothing is written until every download and check has passed: a failing checksum, an unreachable server or a refused version leaves both files as they were, and the command says so.
- A tool without a checksum file gets entries trusted on first use (`verified = ["tofu"]`), which the output says; it is refused before any download when `[policy.tools] allow_tofu = false` (CBK-0452).
- `codebase.toml` is edited in place: one key changes, its comments, order and layout stay. A tool already pinned as a table `[toolchain.tools.<name>]` gets its `version` changed. A tool read `from` a native file or installed by a `source` or a `manager`, an inline table (`[toolchain]`, `[toolchain.tools]`, or the tool's own `{ version = ... }`), or a name with a `.` is refused with nothing written (CBK-0506).
- A tool already pinned at that version, whose entry was made from the same manifest and has every platform, is left as it is, and the command says so. At another version, the pin and the entry are replaced. At the same version with a platform missing (one added to `[toolchain] platforms`), the entries already there are kept and only the missing ones are made.
- A lock that cannot be read is an error (exit 2), never rewritten.
- Both files are written whole or not at all (`write_atomic`, `docs/store.md`): the new lock and the new contract are first written and synced under temporary names, then the lock is renamed onto `codebase.lock`, then the contract onto `codebase.toml`. A failure before the first rename (a read-only directory, a full disk) leaves both files as they were, with exit 4. A failure between the two renames leaves a lock entry that the contract does not pin: the one state `codebase check` already reports (CBK-0453 when the contract pins another version of the tool, CBK-0454 when it does not list the tool), and the command says so; running the same `tool add` again repairs it.

## `codebase setup`, `codebase install`

Installs every tool of `[toolchain.tools]` into the tool store (`docs/store.md`), for the platform of the machine, from `codebase.lock`. `install` is the same command with the same flags.

- Each tool is installed with `codebase_store::install`: the download is verified against the SHA-256 of the lock, always, and kept in `tools/.downloads/`. A tool already installed is not downloaded again: a second run makes no request.
- `--offline`, or `CODEBASE_OFFLINE=1`: no network; the tools are installed from the kept downloads, and a tool whose download is not kept is an error naming it, its platform and its SHA-256 (CBK-0496).
- `--platform <id>`: installs for that platform instead of the machine's, to fill a cache for another system. A machine that is not one of the eight platforms needs it (CBK-0504).
- An entry trusted on first use is installed with an `info` line (CBK-0452), and refused, with nothing downloaded for it, when `[policy.tools] allow_tofu = false`. Without `--frozen`, a tool the lock lacks and whose manifest has no checksum file is refused under that policy as `tool add` refuses it: before any download, with nothing installed or written.
- A tool whose manifest changed since its entry was made is refused (CBK-0449): `codebase tool add` makes the entry again.
- `--frozen`: the lock is never written. A tool of the contract that the lock lacks at its version, or an entry without the platform, is an error naming the tool and the platform (CBK-0455), and nothing is installed. The only requests are the downloads of the URLs of the lock. This is the mode of CI, which the command does not guess from the environment: pass the flag.
- Without `--frozen`, a tool the lock lacks at the contract's version is locked first, as `tool add` locks it (every platform of the contract the manifest lists, and the one installed), and a platform an entry lacks is added to it; `codebase.lock` is written once, before any install, and the output says so. A failure there stops the command with nothing installed and the lock as it was.
- Every tool to lock is checked before the first download: a platform about to be locked whose artifact is of a kind `setup` cannot extract (outside `codebase_fetch::EXTRACTABLE`, today a `tar.xz`) is refused with the errors `tool add` gives (CBK-0490, one per platform, for every such tool), exit 1, no request, nothing installed, and `codebase.toml` and `codebase.lock` byte for byte as they were (MIS-0031). Before, `setup` wrote the lock and then failed on the extraction.
- A tool that fails does not stop the others: each is said, and the command ends with the list of the tools not installed and the exit status of the first.
- The command asks no question and writes nothing in the repository but the lock in the case above. The home of the store is `CODEBASE_HOME` (`docs/store.md`).

## `codebase tool outdated`

For each tool of `[toolchain.tools]`, the latest release of the source of its versions (GitHub releases, a JSON index or git tags, as `tool add` resolves `latest`) and whether it is the pin or differs from it. It writes no file of the repository.

```text
acme 1.2.0: latest release 1.3.0, differs from the pin
acme-b 2.0.0: latest release 2.0.0, same as the pin
acme-c 3.1.0: latest release 3.1.0, same as the pin (cached answer)
```

- The answer of a source is kept for 24 hours under `cache/releases/` of `CODEBASE_HOME`, keyed by the base URL of the API and the repository (`github-releases`), by the URL and the `path` of the index (`json-index`), or by the URL of the repository (`git-tags`), and a line that used it ends with `(cached answer)`. Offline, a kept answer is used; without one the tool is not checked (CBK-0457).
- `--github-api` and `CODEBASE_GITHUB_API` as for `tool add`.
- A source with no release by the rule of `docs/tools.md` is an error on the line of the tool (CBK-0502), never a silent "same as the pin".
- A tool that cannot be checked (no manifest, a rate limit, no network) is said on its line, its error on stderr, and the others are still checked.
- Exit: 0 when every pin checked is its latest release, 10 when one differs (as `codebase check-update`), and the exit status of the first tool that could not be checked otherwise.

## `codebase lock`

Pins the layers of `extends` in `codebase.lock` (`docs/tools.md` says what else the lock holds). The `[[tool]]` and `[files.*]` entries of a lock that is already there are kept as they are: read from it and written back in the layout and the order Codebase writes them (the order of the paths for `[files.*]`), so a lock Codebase wrote changes only in its `[[layer]]` blocks. A `codebase.lock` that exists and cannot be read as a lock (not TOML, not UTF-8, another `version`, an unknown key, a `[[tool]]` entry that cannot be read, not a file) is refused with exit 2 and CBK-0411, naming the file and the reason, and nothing is written: fix or remove the file by hand, then run the command again. A lock whose entries parse but fail the checks of `codebase check` is not refused here; `codebase check` reports them. With no lock, one is created.

## Writes of `codebase.toml` and `codebase.lock`

Every command but `codebase update` and its migrations (which have their own transaction) writes these two files through `write_atomic`: `tool add`, `setup`, `lock`, and `new` and `add` for the lock and the contract they write. A file is written to `<name>.tmp-<pid>-<n>` next to it, synced, and renamed onto it, so a crash leaves the old file or the new one, never a part of one. A crash at the wrong moment can leave such a temporary file next to `codebase.toml` or `codebase.lock`; nothing reads it, nothing removes it, and it can be deleted.

## Writes of `new`, `add` and `update` never go through a link

`codebase new` (with `--into-existing` or not), `codebase add` and the writes of `codebase update` look at every component of a path below the repository root without following links (`symlink_metadata`; a Windows junction counts as a link). They never create, write or remove a file through a symbolic link, below a component that is a link or not a directory, or where a directory or a special file such as a FIFO is:

- `new` keeps such a path as it is, skips it with one line on standard error (`skipped docs/assets/logo.svg (...)`, naming the path and the reason), and writes the other files. A link to a file that exists is the owner's and is reported as `kept`, as a regular file is; the blocks of the layers are merged only into a regular file. `codebase.lock` that exists in any form, a dangling link included, is a lock already there and is refused. When `.codebase/answers.toml` cannot be written (`.codebase` a link), nothing is written and the command exits 1.
- `add` writes nothing at all and exits 1 when a file of the new project would go through a link (`crates` a link to a directory outside), naming the link. A file it inserts a line into (`docs/ARCHITECTURE.md`) that is a link is left alone with a warning, as a missing one is.
- `update` keeps a file that became a link and prints `skipped <path> (...)` after the line of its outcome, also in `--dry-run`; it does not write a `.rej` or `.upstream` file through a link either. A skipped path is not part of the update: a conflict there is not counted, and the path is left out of the pending state, so `--abort` does not restore it and `--continue` does not look at it. When `codebase.toml`, `codebase.lock`, `.codebase/answers.toml` or `.codebase/update/state.json` cannot be written, it stops before writing anything.
- `update --abort` leaves a path that is a link, or below one, as it is, with a `skipped` line. `--continue`, `--abort` and `--handoff` refuse when `.codebase/update/` is reached through a link; `--continue` refuses when `codebase.toml`, `codebase.lock` or `.codebase/answers.toml` is a link, and `--handoff` when `.codebase/update/conflicts/` or the guide is one.

A path from a layer with `..`, `.`, an empty segment, a backslash or a `:` (a drive-relative `C:x` or an alternate data stream on Windows) is never written either.

The guarantee holds when no other process changes the tree while the command runs. A process that swaps a component for a link between the check and the open is followed, for a new file as well as for a file that exists: `create_new` refuses a link only at the last component, and the parents are resolved again when the file is opened (measured in the MIS-0046 review: 15 writes outside in 200 runs of `new`, 24 in 300 of `update`). Closing that race needs `openat` with `O_NOFOLLOW` on each component, a new dependency. A hard link to a file outside the repository is a regular file here and is written in place. Reading through links is not changed: `check` and the merge of `update` still read what a link points to.

## `codebase exec`, `codebase doctor`

Run a command with the tools of the contract first on its PATH, and say what in the machine would make an install or an exec fail: `docs/exec.md`.

## `codebase plan`

The tasks that targets need, in the order they can run, from the `[tasks]` of the contract and the projects of the model; nothing is run or written: `docs/plan.md`. A target may be a workflow, `[workflows.<name>] steps = [...]`: its steps (task targets, and the built-in step `codebase:check`) are planned as one graph, the union of their tasks. A problem of a workflow (CBK-0539), in one text or only once the layers of `extends` are merged with the repository's contract, is a contract error that `codebase check`, `codebase commit-msg`, `codebase plan`, `codebase run` and the commands of the tools above report alike, exit 2. A step may be a table with `needs` and a gate (`targets = []`) that orders groups of tasks: `docs/plan.md`. A step may also have a `matrix` (instances over projects, platforms and values) and a `when` (a CEL condition), as `design/06` section 14 sketches them, expanded and evaluated here from the values `codebase plan` gathers: `--platform <id>` is the platform they see, the machine's by default (`docs/plan.md`, "`matrix` and `when`"). With `--affected --base <rev>`, only the tasks the change from the merge base of `<rev>` and `HEAD` to the working tree can reach, and the tasks they need; the JSON says what was compared, what changed and why each task is there (`docs/plan.md`, "Affected tasks"). The two options go together (exit 2 otherwise); a shallow clone that lacks the history the comparison needs is CBK-0701, exit 4.

## `codebase explain hash`

`codebase explain hash <target>... [--platform <id>] [--affected --base <rev>] [--format text|json]` prints the key of each task of the plan of the targets, every component of the key with its digest, the files the inputs selected and what the key leaves out, or why a task has no key (CBK-0600, CBK-0601, CBK-0603, CBK-0604; CBK-0602 is a warning). `--format json` is `codebase-key/1`. Nothing is run, stored or written, and `codebase run` does not read keys yet: `docs/cache.md`.

## `codebase run`

Runs the tasks the targets need, in the order of the plan, in parallel up to `--jobs`, each in its own process group with a strict environment and the PATH of `codebase exec`, with timeouts, retries, Ctrl-C and a summary; a task of a `resources.class` holds a slot of that class shared by every run of the machine (`docs/resources.md`); a local task cache is off unless `--cache` (or `[cache] enabled = true`) turns it on, `--no-cache` turns it off, and a hit starts no process, restores the outputs and replays the logs: `docs/cache.md`, `docs/run.md`. `codebase run <workflow>` runs the tasks of the workflow's steps as one graph, and its built-in step `codebase:check` runs this binary's own `codebase check` at the root of the repository as a task with no project, with the environment `codebase run` received (not the strict one of the tasks); the steps that need others are barriers (`docs/run.md`); a step with a `matrix` or a `when` runs its instances, and skips (reason `when` or `platform`, counted as passed) those whose condition is false or whose platform is not `--platform` (`docs/run.md`). `codebase run <workflow>` also reports the steps of a workflow as checks: a live block of step lines on a Unix terminal (`--plain` turns it off), transition lines elsewhere, and a final block after the summary; `--report-md <file>` appends the final block as Markdown (for `$GITHUB_STEP_SUMMARY`), `--checks github` posts one completed check run per step instance, and `--json` carries each step's `conclusion` and `title` (`docs/run.md`, "A workflow as checks"; `docs/ci.md`). A run of tasks prints what it printed. `codebase run <target>... --affected --base <rev>` runs the plan of `codebase plan ... --affected --base <rev>`: the affected tasks and the tasks they need, analysed before any task starts (`docs/run.md`).

`codebase run <target>... --observe [--observe-report <file>]` runs the tasks one at a time and reports, after the summary, every file each task wrote outside its declared outputs, and with `--observe-report` writes the report as JSON (`codebase-observe/1`); it never changes the exit code. `--observe` with `--jobs` above 1, or `--observe-report` without `--observe`, is a usage error (exit 2): `docs/observe.md`.

## `codebase check`: CI reporting

- `--annotate github`: after the text output, posts the findings as annotations of a GitHub check run (`GITHUB_TOKEN`, at most 50 per request), or prints them as workflow commands when that cannot be done; the exit code is unchanged, and it goes with the text form only: `docs/ci.md`.
- `--sarif-category <category>`: with `--format sarif`, the category of the run (`runs[0].automationDetails.id`, default `codebase/check`); the SARIF output stays within GitHub's limits and gives each result a fingerprint: `docs/ci.md`.

## Tests

The tests of these commands (`crates/codebase/tests/tool_cli.rs`, `setup.rs`, `frozen_ci.rs`) serve the releases API, the artifacts and the checksum files from a loopback server. A debug build of `codebase` reads `CODEBASE_TEST_LOOPBACK=<port>` and sends every `https://<host>/<path>` request, after the URL has passed the checks of an `https://` one, to `http://127.0.0.1:<port>/<host>/<path>`; a release build does not read it, and those tests pass there without running.
