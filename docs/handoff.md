# Handing an update to an agent

When `codebase update` stops on conflicts it writes `.codebase/update/state.json` and prints
`Hand off to an agent: codebase update --handoff`. Codebase never calls a model: it prepares the
brief and verifies the result (DEC-0044, design/04 section 5.6).

```text
codebase update --handoff
```

writes, from the state only (so it needs no network and is idempotent):

```text
.codebase/update/
  GUIDE.md                       the brief an agent reads first
  conflicts/<path>/base          the old render (absent when it does not exist or could not be reproduced)
  conflicts/<path>/yours         your file before the update (absent when you removed it)
  conflicts/<path>/upstream      the new render (absent when upstream removed the file)
```

`.codebase/update/` is ignored by git. Without a pending update the command exits 1 with
`No update in progress.`

## The guide

`GUIDE.md` is a pure function of `state.json` (`codebase_update::guide`): UTF-8, LF, paths with
`/`, no clock, no absolute path, no colour, so the same state gives the same bytes on every
system. It starts with `<!-- codebase-update-guide/1 -->`, then: the goal, the files the agent may
edit (a fenced block, one path per line, exactly `allowed` of the state), one section per
conflicted file (ownership, kind, line ranges or keys with both values, the changelog excerpt,
the diff of what the local side changed cut at 200 lines, the three versions), the migrations that
ran, the findings of a failed `--continue`, the rules of resolution and how to finish with
`codebase update --continue`.

After a `--continue` that failed on findings, run `--handoff` again: the guide lists the findings
and the files they allow.

## `CHANGELOG.md` of a layer

A layer may have a `CHANGELOG.md` at its root. It is optional and read only for the guide. The
excerpt of an update from `old` to `new` is every section whose heading is `## <version>` or
`## [<version>]` (text after the version, such as a date, is ignored) with a version after `old`
and up to `new`, in file order. A section ends at the next `## ` heading outside a fenced block.
A layer without a changelog is reported as having none.

## The state

The state keeps what the guide needs, with schema `codebase-update-state/1` (the additions are
optional fields): per layer the changelog excerpt, per conflict the layers, regions, key values and
the three versions (text, or hexadecimal for bytes that are not UTF-8), the migration steps that
ran, and the findings of the last failed `--continue`.
