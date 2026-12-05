# Resource classes: machine-wide slots

A task whose `resources.class` is named takes a **slot** of that class before it starts, and holds it until it ends. The slots of a class are shared by every `codebase run` of the machine, in every repository and worktree: two runs in two worktrees no longer run their `heavy` tasks at the same time (`design/06` section 10, DEC-0023). There is no daemon: a slot is a file locked by the operating system, which releases it when the process that holds it ends, however it ends.

The crate `codebase-broker` owns the slot files, the holder files and the configuration of the classes, and nothing else; `codebase run` (`docs/run.md`) takes the slots.

## Classes and slots

A class is a name: lower-case ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-`, and not a name Windows reserves for a device (`con`, `prn`, `aux`, `nul`, `com0` to `com9`, `lpt0` to `lpt9`), on every system. Lower case only, since `Heavy` and `heavy` would share their files on a file system that ignores case. A name holding anything else, `.` and `/` included, is CBK-0536, naming the task; it is never made into a path. A task names at most one class, in its `resources`:

```toml
[tasks.test]
for = "*"
run = "cargo test"
resources = { class = "heavy" }
```

A class has `max_concurrent` slots, 1 unless the configuration says more, for any class name: `heavy` is not special. A slot is the file `$CODEBASE_HOME/locks/slots/<class>.<n>.lock`, `n` from 0 to `max_concurrent - 1`; taking it is an exclusive advisory lock on an open handle of that file (`flock` on Linux and macOS, `LockFileEx` on Windows, through `File::try_lock` of `std`). Each take opens its own handle and never shares it, so a slot held by one task cannot be taken by a second task of the same process either (spike S1 of MIS-0027). Slot files are never removed: on Unix a new file at the path of a removed one could be locked while the old one still is.

`$CODEBASE_HOME` is the home of the tool store (`docs/store.md`): `CODEBASE_HOME` when it is set, else `~/.local/share/codebase` (`%LOCALAPPDATA%\codebase` on Windows). Every run of the machine must use the same one to share the slots.

## When a slot is taken and released

`codebase run` takes the slot immediately before it starts the first process of the task, and keeps it until the task has ended for good:

- **across its retries**: the slot taken for the first attempt is kept through every later attempt and the waits between them (a start that failed is retried after a pause), so that a flaky task does not let another process in between its own attempts;
- **on every failure**: a task that fails, cannot be started, times out, is killed, or is stopped by `--fail-fast` or Ctrl-C releases its slot when it has ended, before the next task of the run waits for it.

A run that does not name a class takes no slot and does not need `$CODEBASE_HOME` for it. A task that is a hit of the local cache (`docs/cache.md`) starts no process and takes no slot, of `--jobs` or of a class, so a class held by another process does not delay it; a task that is not a hit takes its slot as above.

## Waiting

A task that would start while every slot of its class is held **waits**. It does not hold its `resources.cpus` slots of `--jobs` while it waits: other ready tasks start meanwhile. It tries again every 200 ms, and says once, when it starts waiting, then every 30 s:

```text
codebase: packages/b#test: waiting for slot heavy (held by pid 4312 (as last recorded), worktree feat-x, task packages/a#test, 2m10s)
```

What follows `held by` is read from the holder file of the slot (below): the pid of the `codebase` process that recorded it, the last component of its repository's directory, the task id, and how long ago it took the slot. It is a hint, as `as last recorded` says: a process that holds the slot without writing a holder file (a program that locks the file itself, or a holder whose write failed and whose removal of the old file failed too) leaves the last one recorded readable, and the message then names a process that may no longer hold the slot. Do not kill a process on the strength of it alone. The time is left out when the recorded start is in the future, 0, or before 2001 (a value cut short). When there is no holder file, or it is not a regular file or cannot be read, the message says `held by another process`. With several slots, it names the holder of the first slot whose holder file can be read.

Its `timeout` starts when it starts running, not while it waits. Ctrl-C (and `SIGTERM` or `SIGHUP` on Unix), `--fail-fast`, and a failure elsewhere without `--continue` stop a waiting task at once: it has not started, so it is `skipped`, with the reason `waiting for slot <class>`, and the run exits as `docs/run.md` says (130 for Ctrl-C). In the summary, a task skipped while it waited and a task that waited and then ran look like this:

```text
skipped     packages/b#test  not started: interrupted while waiting for slot heavy  0.0s
ok          packages/c#test  1 attempt, waited 4.1s for slot heavy  12.3s
```

Waiters are not queued: each tries again on its own, and a waiter may be passed by a newer one. There is no fairness or priority between processes.

## The holder file

The holder of a slot writes `<class>.<n>.holder` beside it once it holds the lock: its process id, the last component of the repository's directory (never a full path: the waiting message may be pasted), the task id and when it took the slot, as `key=value` lines. It writes them to a new temporary file of the same directory (`<class>.<n>.holder.<pid>.<n>.tmp`, created only if no file has that name) and renames it over the holder file: whatever was at that path, a link included, is replaced, never written through. When the rename fails, the temporary file is removed if this write created it (a file that was already at its name is never removed, whoever put it there), and so is the old holder file if it can be, so that no older holder's data is shown; the task runs either way. A temporary file is left behind only when the process dies between the two steps; the next holder of that slot removes it once it holds the lock, before it writes its own holder file. It removes only regular files whose name is exactly `<class>.<n>.holder.<pid>.<counter>.tmp` for that class and slot, the pid and the counter in plain digits with no leading zero, and a pid that is not its own (a file at a name of its own process is none it made); a link, a directory or any other name is left as it is.

A waiter reads the holder file only to say whom it waits for, only while the lock of the slot really is held (a holder file whose lock is free is stale and is ignored), only when it is a regular file (not a link, not a FIFO, which could block the read), and at most 4 KiB of it. It is not removed when its holder leaves: the next holder replaces it. For an instant after a slot is taken, before the new holder has replaced it, the file still names the previous holder. Values are written with their control characters (Unicode `Cc`, and the byte order mark) escaped and cut at 200 characters; other characters, bidirectional overrides included, are kept as they are: they cannot end a line or drive a terminal, but they can make a value look different from what it is.

## Who may write under `$CODEBASE_HOME/locks`

Only the user who runs Codebase. A shared or world-writable `$CODEBASE_HOME` is not supported:

- Nothing under `locks` is followed when it is a link: `locks` and `locks/slots` must be real directories and each slot file a regular file, or the take is refused (CBK-0538, naming the path relative to `$CODEBASE_HOME`); a holder file that is not a regular file is ignored. A slot file that does not exist is created with `create_new`, never through a link. A file is looked at, then opened, and the file opened must be the one looked at, or it is refused (a slot file: CBK-0538) or ignored (a holder file): on Unix its device and inode numbers are compared with those seen before the open, so a file swapped in between, a link to another file included, is never locked or read. On Windows `std` gives no stable way to read the identity of an open file: the path is looked at again after the open and must still be a regular file, not a link, but a regular file swapped for another regular file between the look and the open is not seen there. A FIFO swapped in at a holder file at that instant would still block the waiter that opens it; all of this needs the write access only the owner may have.
- On Unix, `locks` and `locks/slots` are created with mode `0700` and the slot and holder files with `0600`, whatever the umask (which can only narrow them): another user cannot open them, and gets CBK-0538 instead of waiting. Two users do not share slots. A directory or a file that already exists keeps its mode. On Windows they get the default permissions of their directory.
- Removing `locks/slots`, or a slot file, while a slot is held breaks the exclusion: the holder keeps its lock on the removed file, and a new run creates a new file and takes the slot at once. Never remove them while a run may hold one.

## Configuration

`max_concurrent` per class comes from `$CODEBASE_HOME/config.toml`, not from the repository: the resources of a machine are infrastructure (`design/05` section 8, `design/06` section 10). `design/06` names `~/.config/codebase/config.toml`; this version reads the file from `$CODEBASE_HOME` so that no new location is added, and the location may move later. The same file holds the `[cache]` table of the local cache, `enabled = <bool>` and `max_size = "<size>"` (`docs/cache.md`), with one reader: a run reads it for the cache when it is given neither `--cache` nor `--no-cache`, and a file that is not understood and has no `[cache]` table is left to the classes, so a run that names no class still does not fail on it. The file also holds the `[remote]` table of the remote cache (`docs/remote-cache.md`): `endpoint`, `instance`, `authorization_env` (the name of a variable, never a secret), `write` and `trusted_refs`; a file that is not understood and has a `[remote]` table is an error for every run that uses the cache.

```toml
[resources.class.heavy]
max_concurrent = 2

[resources.class.db]
max_concurrent = 1
```

The file holds only `[resources.class.<name>]` tables, each with at most one `max_concurrent`, an integer from 1, in plain digits with no leading zero, and `#` comments. A byte order mark at its start is refused. Anything else (another table or key, a quoted or dotted key, a value that is not such an integer, a class name that is not valid, a table or a key written twice) is CBK-0537, with the file, the key and the line: exit 2, nothing started. A file that does not exist means the defaults. It is read only when a task of the run names a class.

## Limits

- **Memory is not enforced.** `resources.memory` is parsed by the contract and carried, and nothing counts it; the machine-level `memory` and `cpus` of `design/06` section 10 are not read (the second step of DEC-0023).
- **A killed holder's children.** When the `codebase` process that holds a slot is killed (`kill -9`), the system releases the slot at once, but the processes of its task may still run (`docs/run.md`: nothing stops them when Codebase itself is killed). The next holder then runs beside them: the slot protects less than it promises until they end.
- **Shared homes**: a shared or world-writable `$CODEBASE_HOME`, and removing `locks/slots` or a slot file while held, above.
- **Advisory locks** bind only the processes that take them: a program that does not use Codebase is not held back by a slot.
- **Local file systems only.** Advisory locks may not work on a network file system (NFS, SMB): `$CODEBASE_HOME` must be on a local disk, or two machines, or even two processes, may hold one slot.
- **The configuration's location**, above, may move to `~/.config/codebase/config.toml` later.
- **No fairness** between waiting processes, above.

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are `CBK-0536` to `CBK-0538`, in `codebase_broker::codes`.

- CBK-0536: the `resources.class` of a task is not a valid class name (lower-case ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-`, not `con`, `prn`, `aux`, `nul`, `com0` to `com9`, `lpt0` to `lpt9`); the message names the task. Nothing is started. Rename the class.
- CBK-0537: `$CODEBASE_HOME/config.toml` cannot be read, is not UTF-8, or holds what this version does not read: another table or key, a `max_concurrent` that is not an integer from 1, a class name that is not valid, a table or a key written twice. The message has the file, the key and the line; nothing is started (exit 2). Write only `[resources.class.<name>]` tables with `max_concurrent = <integer>` a `[cache]` table with `enabled` and `max_size`, and a `[remote]` table with `endpoint` (`docs/remote-cache.md`), or remove the file.
- CBK-0538: a slot file of `$CODEBASE_HOME/locks/slots`, or one of those directories, is not a regular file or a directory (a link, a FIFO), or cannot be created, opened or locked for another reason than another holder (permissions, another user's file, a full disk, a file system without locks). The message names the path relative to `$CODEBASE_HOME`. The task has failed to start. Remove what is not a directory or a regular file, check the permissions and the free space of `CODEBASE_HOME`, on a local file system and writable by you alone.
