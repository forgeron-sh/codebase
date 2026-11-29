# Resource classes: machine-wide slots

A task whose `resources.class` is named takes a **slot** of that class before it starts, and holds it until it ends. The slots of a class are shared by every `codebase run` of the machine, in every repository and worktree: two runs in two worktrees no longer run their `heavy` tasks at the same time (`design/06` section 10, DEC-0023). There is no daemon: a slot is a file locked by the operating system, which releases it when the process that holds it ends, however it ends.

The crate `codebase-broker` owns the slot files, the holder files and the configuration of the classes, and nothing else; `codebase run` (`docs/run.md`) takes the slots.

## Classes and slots

A class is a name: ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-` (a name holding anything else, `.` and `/` included, is CBK-0536, naming the task; it is never made into a path). A task names at most one class, in its `resources`:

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

A run that does not name a class takes no slot, does not read the configuration and does not need `$CODEBASE_HOME` for it.

## Waiting

A task that would start while every slot of its class is held **waits**. It does not hold its `resources.cpus` slots of `--jobs` while it waits: other ready tasks start meanwhile. It tries again every 200 ms, and says once, when it starts waiting, then every 30 s:

```text
codebase: packages/b#test: waiting for slot heavy (held by pid 4312, worktree feat-x, task packages/a#test, 2m10s)
```

The pid is that of the `codebase` process that holds the slot, the worktree the last component of its repository's directory, the task its id, and the time how long it has held the slot. When the holder file is missing or cannot be read, the message says `held by another process`. With several slots, it names the holder of the first slot whose holder file can be read.

Its `timeout` starts when it starts running, not while it waits. Ctrl-C (and `SIGTERM` or `SIGHUP` on Unix), `--fail-fast`, and a failure elsewhere without `--continue` stop a waiting task at once: it has not started, so it is `skipped`, with the reason `waiting for slot <class>`, and the run exits as `docs/run.md` says (130 for Ctrl-C). In the summary, a task skipped while it waited and a task that waited and then ran look like this:

```text
skipped     packages/b#test  not started: interrupted while waiting for slot heavy  0.0s
ok          packages/c#test  1 attempt, waited 4.1s for slot heavy  12.3s
```

Waiters are not queued: each tries again on its own, and a waiter may be passed by a newer one. There is no fairness or priority between processes.

## The holder file

The holder of a slot writes `<class>.<n>.holder` beside it once it holds the lock: its process id, the last component of the repository's directory (never a full path: the waiting message may be pasted), the task id and when it took the slot, as `key=value` lines. A waiter reads it only to say whom it waits for, and only when the lock of the slot really is held: a holder file whose lock is free is stale and is ignored, and the next holder overwrites it. It is never removed. For an instant after a slot is taken, before the new holder has written it, the file may still name the previous holder. A holder file that cannot be written does not fail the task: its waiters say `held by another process`. Values are written with their control characters escaped and cut at 200 characters, and read as text only.

## Configuration

`max_concurrent` per class comes from `$CODEBASE_HOME/config.toml`, not from the repository: the resources of a machine are infrastructure (`design/05` section 8, `design/06` section 10). `design/06` names `~/.config/codebase/config.toml`; this version reads the file from `$CODEBASE_HOME` so that no new location is added, and the location may move later.

```toml
[resources.class.heavy]
max_concurrent = 2

[resources.class.db]
max_concurrent = 1
```

The file holds only `[resources.class.<name>]` tables, each with at most one `max_concurrent`, an integer from 1, in plain digits, and `#` comments. Anything else (another table or key, a quoted or dotted key, a value that is not such an integer, a class name that is not valid, a table or a key written twice) is CBK-0537, with the file, the key and the line: exit 2, nothing started. A file that does not exist means the defaults. It is read only when a task of the run names a class.

## Limits

- **Memory is not enforced.** `resources.memory` is parsed by the contract and carried, and nothing counts it; the machine-level `memory` and `cpus` of `design/06` section 10 are not read (the second step of DEC-0023).
- **A killed holder's children.** When the `codebase` process that holds a slot is killed (`kill -9`), the system releases the slot at once, but the processes of its task may still run (`docs/run.md`: nothing stops them when Codebase itself is killed). The next holder then runs beside them: the slot protects less than it promises until they end.
- **Advisory locks** bind only the processes that take them: a program that does not use Codebase is not held back by a slot.
- **Local file systems only.** Advisory locks may not work on a network file system (NFS, SMB): `$CODEBASE_HOME` must be on a local disk, or two machines, or even two processes, may hold one slot.
- **The configuration's location**, above, may move to `~/.config/codebase/config.toml` later.
- **No fairness** between waiting processes, above.

## Error codes

Each error has a code, what, why, fix and a docs link (DEC-0039). The codes are `CBK-0536` to `CBK-0538`, in `codebase_broker::codes`.

- CBK-0536: the `resources.class` of a task is not a valid class name (ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting with `-`); the message names the task. Nothing is started. Rename the class.
- CBK-0537: `$CODEBASE_HOME/config.toml` cannot be read, is not UTF-8, or holds what this version does not read: another table or key, a `max_concurrent` that is not an integer from 1, a class name that is not valid, a table or a key written twice. The message has the file, the key and the line; nothing is started (exit 2). Write only `[resources.class.<name>]` tables with `max_concurrent = <integer>`, or remove the file.
- CBK-0538: a slot file of `$CODEBASE_HOME/locks/slots` cannot be created, opened or locked, for another reason than another holder (permissions, a full disk, a file system without locks). The task has failed to start. Check the permissions and the free space of `CODEBASE_HOME`, on a local file system.
